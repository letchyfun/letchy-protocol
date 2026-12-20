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
pub struct Liquidate<'info> {
    pub liquidator: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Box<Account<'info, ProtocolConfig>>,
    #[account(
        mut,
        seeds = [VAULT_SEED, vault.collateral_mint.as_ref(), vault.borrow_mint.as_ref()],
        bump = vault.bump,
        has_one = borrow_mint,
        has_one = collateral_mint,
        has_one = liquidity_vault,
        has_one = collateral_vault,
    )]
    pub vault: Box<Account<'info, RuneVault>>,
    /// CHECK: owner of the position being liquidated; used only as a PDA seed.
    pub position_owner: UncheckedAccount<'info>,
    #[account(
        mut,
        seeds = [POSITION_SEED, vault.key().as_ref(), position_owner.key().as_ref()],
        bump = position.bump,
        constraint = position.owner == position_owner.key() @ LetchyError::InsufficientBalance,
    )]
    pub position: Box<Account<'info, UserPosition>>,
    pub borrow_mint: Box<InterfaceAccount<'info, Mint>>,
    pub collateral_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub liquidity_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut)]
    pub collateral_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(
        mut,
        token::mint = borrow_mint,
        token::authority = liquidator,
        token::token_program = borrow_token_program,
    )]
    pub liquidator_borrow_account: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(
        mut,
        token::mint = collateral_mint,
        token::token_program = collateral_token_program,
    )]
    pub liquidator_collateral_account: Box<InterfaceAccount<'info, TokenAccount>>,
    pub borrow_token_program: Interface<'info, TokenInterface>,
    pub collateral_token_program: Interface<'info, TokenInterface>,
}

/// Liquidate an unhealthy position (health factor < 1.0 at the liquidation threshold).
///
/// The liquidator repays up to `repay_amount` of the position's debt and receives
/// collateral worth the repayment plus `liq_bonus_bps`. Allowed while paused.
pub fn handle_liquidate(ctx: Context<Liquidate>, repay_amount: u64) -> Result<()> {
    require!(repay_amount > 0, LetchyError::ZeroAmount);
    let now = Clock::get()?.unix_timestamp;
    let fee_bps = ctx.accounts.config.fee_bps;
    let vault = &mut ctx.accounts.vault;
    crate::accrue::accrue(vault, fee_bps, now)?;

    let price = fresh_price(vault, &ctx.accounts.config, now)?;

    let position = &mut ctx.accounts.position;
    require!(position.borrow_shares > 0, LetchyError::NoDebt);
    let debt = position_debt(position.borrow_shares, vault)?;
    let value = collateral_value(position.collateral_amount, price, vault)?;
    require!(
        !math::is_healthy(value, vault.liq_threshold_bps, debt).ok_or(LetchyError::MathOverflow)?,
        LetchyError::PositionHealthy
    );

    let quote = math::liquidation_quote(
        repay_amount,
        debt,
        position.collateral_amount,
        price,
        vault.collateral_decimals,
        vault.liq_bonus_bps,
    )
    .ok_or(LetchyError::MathOverflow)?;
    require!(
        quote.repay_amount > 0 && quote.seize_amount > 0,
        LetchyError::DustAmount
    );

    // Shares burned proportional to the repaid debt; full close burns all shares.
    let shares_burned = if quote.repay_amount >= debt {
        position.borrow_shares
    } else {
        math::repay_shares_for_amount(quote.repay_amount, vault.borrow_index)
            .ok_or(LetchyError::MathOverflow)?
            .min(position.borrow_shares)
    };

    transfer_checked(
        CpiContext::new(
            ctx.accounts.borrow_token_program.key(),
            TransferChecked {
                from: ctx.accounts.liquidator_borrow_account.to_account_info(),
                mint: ctx.accounts.borrow_mint.to_account_info(),
                to: ctx.accounts.liquidity_vault.to_account_info(),
                authority: ctx.accounts.liquidator.to_account_info(),
            },
        ),
        quote.repay_amount,
        ctx.accounts.borrow_mint.decimals,
    )?;

    let seed_data = crate::accrue::VaultSignerSeeds::new(vault);
    let seeds = seed_data.seeds();
    let signer = &[&seeds[..]];
    transfer_checked(
        CpiContext::new_with_signer(
            ctx.accounts.collateral_token_program.key(),
            TransferChecked {
                from: ctx.accounts.collateral_vault.to_account_info(),
                mint: ctx.accounts.collateral_mint.to_account_info(),
                to: ctx.accounts.liquidator_collateral_account.to_account_info(),
                authority: vault.to_account_info(),
            },
            signer,
        ),
        quote.seize_amount,
        ctx.accounts.collateral_mint.decimals,
    )?;

    position.borrow_shares -= shares_burned;
    position.collateral_amount -= quote.seize_amount;
    vault.total_borrow_shares = vault.total_borrow_shares.saturating_sub(shares_burned);
    vault.total_borrowed = vault.total_borrowed.saturating_sub(quote.repay_amount);
    if vault.total_borrow_shares == 0 {
        vault.total_borrowed = 0;
    }
    Ok(())
}
