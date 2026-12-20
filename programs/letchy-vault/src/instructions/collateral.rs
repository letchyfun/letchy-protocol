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
pub struct DepositCollateral<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Box<Account<'info, ProtocolConfig>>,
    #[account(
        mut,
        seeds = [VAULT_SEED, vault.collateral_mint.as_ref(), vault.borrow_mint.as_ref()],
        bump = vault.bump,
        has_one = collateral_mint,
        has_one = collateral_vault,
    )]
    pub vault: Box<Account<'info, RuneVault>>,
    #[account(
        init_if_needed,
        payer = owner,
        space = 8 + UserPosition::INIT_SPACE,
        seeds = [POSITION_SEED, vault.key().as_ref(), owner.key().as_ref()],
        bump
    )]
    pub position: Box<Account<'info, UserPosition>>,
    pub collateral_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub collateral_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(
        mut,
        token::mint = collateral_mint,
        token::authority = owner,
        token::token_program = collateral_token_program,
    )]
    pub owner_collateral_account: Box<InterfaceAccount<'info, TokenAccount>>,
    pub collateral_token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

pub fn handle_deposit_collateral(ctx: Context<DepositCollateral>, amount: u64) -> Result<()> {
    require!(amount > 0, LetchyError::ZeroAmount);
    require!(!ctx.accounts.config.paused, LetchyError::ProtocolPaused);

    transfer_checked(
        CpiContext::new(
            ctx.accounts.collateral_token_program.key(),
            TransferChecked {
                from: ctx.accounts.owner_collateral_account.to_account_info(),
                mint: ctx.accounts.collateral_mint.to_account_info(),
                to: ctx.accounts.collateral_vault.to_account_info(),
                authority: ctx.accounts.owner.to_account_info(),
            },
        ),
        amount,
        ctx.accounts.collateral_mint.decimals,
    )?;

    let vault_key = ctx.accounts.vault.key();
    let position = &mut ctx.accounts.position;
    if position.vault == Pubkey::default() {
        position.vault = vault_key;
        position.owner = ctx.accounts.owner.key();
        position.bump = ctx.bumps.position;
    }
    position.collateral_amount = position
        .collateral_amount
        .checked_add(amount)
        .ok_or(LetchyError::MathOverflow)?;
    Ok(())
}

#[derive(Accounts)]
pub struct WithdrawCollateral<'info> {
    pub owner: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Box<Account<'info, ProtocolConfig>>,
    #[account(
        mut,
        seeds = [VAULT_SEED, vault.collateral_mint.as_ref(), vault.borrow_mint.as_ref()],
        bump = vault.bump,
        has_one = collateral_mint,
        has_one = collateral_vault,
    )]
    pub vault: Box<Account<'info, RuneVault>>,
    #[account(
        mut,
        seeds = [POSITION_SEED, vault.key().as_ref(), owner.key().as_ref()],
        bump = position.bump,
        constraint = position.owner == owner.key() @ LetchyError::InsufficientBalance,
    )]
    pub position: Box<Account<'info, UserPosition>>,
    pub collateral_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub collateral_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = collateral_mint, token::token_program = collateral_token_program)]
    pub owner_collateral_account: Box<InterfaceAccount<'info, TokenAccount>>,
    pub collateral_token_program: Interface<'info, TokenInterface>,
}

/// Withdraw collateral. If the position has debt, the oracle must be fresh and the
/// position must keep a health factor >= 1.0 (liquidation threshold) afterwards.
/// Allowed while paused.
pub fn handle_withdraw_collateral(ctx: Context<WithdrawCollateral>, amount: u64) -> Result<()> {
    require!(amount > 0, LetchyError::ZeroAmount);
    let now = Clock::get()?.unix_timestamp;
    let fee_bps = ctx.accounts.config.fee_bps;
    let vault = &mut ctx.accounts.vault;
    crate::accrue::accrue(vault, fee_bps, now)?;

    let position = &mut ctx.accounts.position;
    require!(
        amount <= position.collateral_amount,
        LetchyError::InsufficientBalance
    );
    let remaining = position.collateral_amount - amount;

    if position.borrow_shares > 0 {
        let price = fresh_price(vault, &ctx.accounts.config, now)?;
        let debt = position_debt(position.borrow_shares, vault)?;
        let value = collateral_value(remaining, price, vault)?;
        require!(
            math::is_healthy(value, vault.liq_threshold_bps, debt)
                .ok_or(LetchyError::MathOverflow)?,
            LetchyError::UnhealthyPosition
        );
    }

    let seed_data = crate::accrue::VaultSignerSeeds::new(vault);
    let seeds = seed_data.seeds();
    let signer = &[&seeds[..]];
    transfer_checked(
        CpiContext::new_with_signer(
            ctx.accounts.collateral_token_program.key(),
            TransferChecked {
                from: ctx.accounts.collateral_vault.to_account_info(),
                mint: ctx.accounts.collateral_mint.to_account_info(),
                to: ctx.accounts.owner_collateral_account.to_account_info(),
                authority: vault.to_account_info(),
            },
            signer,
        ),
        amount,
        ctx.accounts.collateral_mint.decimals,
    )?;

    ctx.accounts.position.collateral_amount = remaining;
    Ok(())
}
