use anchor_lang::prelude::*;
use anchor_spl::token_interface::{
    transfer_checked, Mint, TokenAccount, TokenInterface, TransferChecked,
};

use crate::accrue::{collateral_value, fresh_price, position_debt};
use crate::constants::*;
use crate::errors::LetchyError;
use crate::math;
use crate::state::{ProtocolConfig, RuneVault, UserPosition};

#[derive(Accounts)]
pub struct Borrow<'info> {
    pub owner: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Box<Account<'info, ProtocolConfig>>,
    #[account(
        mut,
        seeds = [VAULT_SEED, vault.collateral_mint.as_ref(), vault.borrow_mint.as_ref()],
        bump = vault.bump,
        has_one = borrow_mint,
        has_one = liquidity_vault,
    )]
    pub vault: Box<Account<'info, RuneVault>>,
    #[account(
        mut,
        seeds = [POSITION_SEED, vault.key().as_ref(), owner.key().as_ref()],
        bump = position.bump,
        constraint = position.owner == owner.key() @ LetchyError::InsufficientBalance,
    )]
    pub position: Box<Account<'info, UserPosition>>,
    pub borrow_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub liquidity_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = borrow_mint, token::token_program = borrow_token_program)]
    pub owner_borrow_account: Box<InterfaceAccount<'info, TokenAccount>>,
    pub borrow_token_program: Interface<'info, TokenInterface>,
}

pub fn handle_borrow(ctx: Context<Borrow>, amount: u64) -> Result<()> {
    require!(amount > 0, LetchyError::ZeroAmount);
    require!(!ctx.accounts.config.paused, LetchyError::ProtocolPaused);
    let now = Clock::get()?.unix_timestamp;
    let fee_bps = ctx.accounts.config.fee_bps;
    let vault = &mut ctx.accounts.vault;
    crate::accrue::accrue(vault, fee_bps, now)?;

    let price = fresh_price(vault, &ctx.accounts.config, now)?;

    let position = &mut ctx.accounts.position;
    let current_debt = position_debt(position.borrow_shares, vault)?;
    let new_debt = current_debt
        .checked_add(amount)
        .ok_or(LetchyError::MathOverflow)?;

    let value = collateral_value(position.collateral_amount, price, vault)?;
    require!(
        math::within_max_ltv(value, vault.max_ltv_bps, new_debt).ok_or(LetchyError::MathOverflow)?,
        LetchyError::UnhealthyPosition
    );

    let new_total_borrowed = vault
        .total_borrowed
        .checked_add(amount)
        .ok_or(LetchyError::MathOverflow)?;
    require!(
        new_total_borrowed <= vault.borrow_cap,
        LetchyError::BorrowCapExceeded
    );

    let available_cash = ctx
        .accounts
        .liquidity_vault
        .amount
        .saturating_sub(vault.protocol_reserves);
    require!(amount <= available_cash, LetchyError::InsufficientLiquidity);

    let shares = math::borrow_shares_for_amount(amount, vault.borrow_index)
        .ok_or(LetchyError::MathOverflow)?;
    require!(shares > 0, LetchyError::DustAmount);

    let seed_data = crate::accrue::VaultSignerSeeds::new(vault);
    let seeds = seed_data.seeds();
    let signer = &[&seeds[..]];
    transfer_checked(
        CpiContext::new_with_signer(
            ctx.accounts.borrow_token_program.key(),
            TransferChecked {
                from: ctx.accounts.liquidity_vault.to_account_info(),
                mint: ctx.accounts.borrow_mint.to_account_info(),
                to: ctx.accounts.owner_borrow_account.to_account_info(),
                authority: vault.to_account_info(),
            },
            signer,
        ),
        amount,
        ctx.accounts.borrow_mint.decimals,
    )?;

    vault.total_borrowed = new_total_borrowed;
    vault.total_borrow_shares = vault
        .total_borrow_shares
        .checked_add(shares)
        .ok_or(LetchyError::MathOverflow)?;
    position.borrow_shares = position
        .borrow_shares
        .checked_add(shares)
        .ok_or(LetchyError::MathOverflow)?;
    Ok(())
}

#[derive(Accounts)]
pub struct Repay<'info> {
    pub payer: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Box<Account<'info, ProtocolConfig>>,
    #[account(
        mut,
        seeds = [VAULT_SEED, vault.collateral_mint.as_ref(), vault.borrow_mint.as_ref()],
        bump = vault.bump,
        has_one = borrow_mint,
        has_one = liquidity_vault,
    )]
    pub vault: Box<Account<'info, RuneVault>>,
    /// CHECK: owner of the position being repaid; used only as a PDA seed.
    pub position_owner: UncheckedAccount<'info>,
    #[account(
        mut,
        seeds = [POSITION_SEED, vault.key().as_ref(), position_owner.key().as_ref()],
        bump = position.bump,
        constraint = position.owner == position_owner.key() @ LetchyError::InsufficientBalance,
    )]
    pub position: Box<Account<'info, UserPosition>>,
    pub borrow_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub liquidity_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(
        mut,
        token::mint = borrow_mint,
        token::authority = payer,
        token::token_program = borrow_token_program,
    )]
    pub payer_borrow_account: Box<InterfaceAccount<'info, TokenAccount>>,
    pub borrow_token_program: Interface<'info, TokenInterface>,
}

/// Repay debt on a position. Anyone may repay on behalf of a position owner.
/// Pass `u64::MAX` to repay the full debt. The transferred amount is capped at the
/// outstanding debt. Allowed while paused.
pub fn handle_repay(ctx: Context<Repay>, amount: u64) -> Result<u64> {
    require!(amount > 0, LetchyError::ZeroAmount);
    let now = Clock::get()?.unix_timestamp;
    let fee_bps = ctx.accounts.config.fee_bps;
    let vault = &mut ctx.accounts.vault;
    crate::accrue::accrue(vault, fee_bps, now)?;

    let position = &mut ctx.accounts.position;
    require!(position.borrow_shares > 0, LetchyError::NoDebt);
    let debt = position_debt(position.borrow_shares, vault)?;

    let (repay_amount, shares_burned) = if amount >= debt {
        (debt, position.borrow_shares)
    } else {
        let shares = math::repay_shares_for_amount(amount, vault.borrow_index)
            .ok_or(LetchyError::MathOverflow)?;
        (amount, shares.min(position.borrow_shares))
    };
    require!(
        repay_amount > 0 && shares_burned > 0,
        LetchyError::DustAmount
    );

    transfer_checked(
        CpiContext::new(
            ctx.accounts.borrow_token_program.key(),
            TransferChecked {
                from: ctx.accounts.payer_borrow_account.to_account_info(),
                mint: ctx.accounts.borrow_mint.to_account_info(),
                to: ctx.accounts.liquidity_vault.to_account_info(),
                authority: ctx.accounts.payer.to_account_info(),
            },
        ),
        repay_amount,
        ctx.accounts.borrow_mint.decimals,
    )?;

    position.borrow_shares -= shares_burned;
    vault.total_borrow_shares = vault.total_borrow_shares.saturating_sub(shares_burned);
    vault.total_borrowed = vault.total_borrowed.saturating_sub(repay_amount);
    if vault.total_borrow_shares == 0 {
        // Clear rounding dust once every loan is closed.
        vault.total_borrowed = 0;
    }
    Ok(repay_amount)
}
