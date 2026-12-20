use anchor_lang::prelude::*;
use anchor_spl::token_interface::{
    transfer_checked, Mint, TokenAccount, TokenInterface, TransferChecked,
};

use crate::constants::*;
use crate::errors::LetchyError;
use crate::math;
use crate::state::{ProtocolConfig, RuneVault, UserPosition};

#[derive(Accounts)]
pub struct SupplyLiquidity<'info> {
    #[account(mut)]
    pub supplier: Signer<'info>,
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
        init_if_needed,
        payer = supplier,
        space = 8 + UserPosition::INIT_SPACE,
        seeds = [POSITION_SEED, vault.key().as_ref(), supplier.key().as_ref()],
        bump
    )]
    pub position: Box<Account<'info, UserPosition>>,
    pub borrow_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub liquidity_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(
        mut,
        token::mint = borrow_mint,
        token::authority = supplier,
        token::token_program = borrow_token_program,
    )]
    pub supplier_borrow_account: Box<InterfaceAccount<'info, TokenAccount>>,
    pub borrow_token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

pub fn handle_supply_liquidity(ctx: Context<SupplyLiquidity>, amount: u64) -> Result<()> {
    require!(amount > 0, LetchyError::ZeroAmount);
    require!(!ctx.accounts.config.paused, LetchyError::ProtocolPaused);
    let now = Clock::get()?.unix_timestamp;
    let fee_bps = ctx.accounts.config.fee_bps;
    let vault = &mut ctx.accounts.vault;
    crate::accrue::accrue(vault, fee_bps, now)?;

    let shares =
        math::supply_shares_for_deposit(amount, vault.total_supply_shares, vault.total_supplied)
            .ok_or(LetchyError::MathOverflow)?;
    require!(shares > 0, LetchyError::DustAmount);

    transfer_checked(
        CpiContext::new(
            ctx.accounts.borrow_token_program.key(),
            TransferChecked {
                from: ctx.accounts.supplier_borrow_account.to_account_info(),
                mint: ctx.accounts.borrow_mint.to_account_info(),
                to: ctx.accounts.liquidity_vault.to_account_info(),
                authority: ctx.accounts.supplier.to_account_info(),
            },
        ),
        amount,
        ctx.accounts.borrow_mint.decimals,
    )?;

    vault.total_supplied = vault
        .total_supplied
        .checked_add(amount)
        .ok_or(LetchyError::MathOverflow)?;
    vault.total_supply_shares = vault
        .total_supply_shares
        .checked_add(shares)
        .ok_or(LetchyError::MathOverflow)?;

    let position = &mut ctx.accounts.position;
    if position.vault == Pubkey::default() {
        position.vault = vault.key();
        position.owner = ctx.accounts.supplier.key();
        position.bump = ctx.bumps.position;
    }
    position.supply_shares = position
        .supply_shares
        .checked_add(shares)
        .ok_or(LetchyError::MathOverflow)?;
    Ok(())
}

#[derive(Accounts)]
pub struct WithdrawLiquidity<'info> {
    pub supplier: Signer<'info>,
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
        seeds = [POSITION_SEED, vault.key().as_ref(), supplier.key().as_ref()],
        bump = position.bump,
        constraint = position.owner == supplier.key() @ LetchyError::InsufficientBalance,
    )]
    pub position: Box<Account<'info, UserPosition>>,
    pub borrow_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub liquidity_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = borrow_mint, token::token_program = borrow_token_program)]
    pub supplier_borrow_account: Box<InterfaceAccount<'info, TokenAccount>>,
    pub borrow_token_program: Interface<'info, TokenInterface>,
}

/// Withdraw supplied liquidity. Pass `u64::MAX` to withdraw the full supplied balance.
/// Allowed while paused so suppliers can exit.
pub fn handle_withdraw_liquidity(ctx: Context<WithdrawLiquidity>, amount: u64) -> Result<()> {
    require!(amount > 0, LetchyError::ZeroAmount);
    let now = Clock::get()?.unix_timestamp;
    let fee_bps = ctx.accounts.config.fee_bps;
    let vault = &mut ctx.accounts.vault;
    crate::accrue::accrue(vault, fee_bps, now)?;

    let position = &mut ctx.accounts.position;
    require!(position.supply_shares > 0, LetchyError::InsufficientBalance);

    let max_amount = math::assets_for_supply_shares(
        position.supply_shares,
        vault.total_supply_shares,
        vault.total_supplied,
    )
    .ok_or(LetchyError::MathOverflow)?;

    let (amount, shares) = if amount == u64::MAX || amount >= max_amount {
        (max_amount, position.supply_shares)
    } else {
        let shares = math::supply_shares_for_withdraw(
            amount,
            vault.total_supply_shares,
            vault.total_supplied,
        )
        .ok_or(LetchyError::MathOverflow)?;
        (amount, shares)
    };
    require!(amount > 0 && shares > 0, LetchyError::DustAmount);
    require!(
        shares <= position.supply_shares,
        LetchyError::InsufficientBalance
    );

    // Withdrawable = min(cash - protocol reserves, total_supplied - total_borrowed).
    let available_cash = ctx
        .accounts
        .liquidity_vault
        .amount
        .saturating_sub(vault.protocol_reserves);
    let unborrowed = vault.total_supplied.saturating_sub(vault.total_borrowed);
    require!(
        amount <= available_cash.min(unborrowed),
        LetchyError::WithdrawExceedsLiquidity
    );

    let seed_data = crate::accrue::VaultSignerSeeds::new(vault);
    let seeds = seed_data.seeds();
    let signer = &[&seeds[..]];
    transfer_checked(
        CpiContext::new_with_signer(
            ctx.accounts.borrow_token_program.key(),
            TransferChecked {
                from: ctx.accounts.liquidity_vault.to_account_info(),
                mint: ctx.accounts.borrow_mint.to_account_info(),
                to: ctx.accounts.supplier_borrow_account.to_account_info(),
                authority: vault.to_account_info(),
            },
            signer,
        ),
        amount,
        ctx.accounts.borrow_mint.decimals,
    )?;

    vault.total_supplied = vault.total_supplied.saturating_sub(amount);
    vault.total_supply_shares = vault
        .total_supply_shares
        .checked_sub(shares)
        .ok_or(LetchyError::MathOverflow)?;
    position.supply_shares -= shares;

    // If the last supplier exits, sweep rounding dust into reserves accounting by resetting.
    if vault.total_supply_shares == 0 {
        vault.total_supplied = 0;
    }
    Ok(())
}
