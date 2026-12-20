use anchor_lang::prelude::*;

use crate::constants::*;
use crate::errors::LetchyError;
use crate::state::{ProtocolConfig, RuneVault};

#[derive(Accounts)]
pub struct UpdateOraclePrice<'info> {
    pub oracle_authority: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Box<Account<'info, ProtocolConfig>>,
    #[account(
        mut,
        seeds = [VAULT_SEED, vault.collateral_mint.as_ref(), vault.borrow_mint.as_ref()],
        bump = vault.bump,
        has_one = oracle_authority @ LetchyError::UnauthorizedOracle,
    )]
    pub vault: Box<Account<'info, RuneVault>>,
}

/// Post a new price for the vault's collateral.
///
/// `price_e8`: price of one whole collateral token denominated in borrow-asset base units,
/// scaled by 1e8.
/// `timestamp`: source timestamp of the price (unix seconds). Must not be older than the
/// stored price, must not be in the future, and must be within the staleness window.
pub fn handle_update_oracle_price(
    ctx: Context<UpdateOraclePrice>,
    price_e8: u128,
    timestamp: i64,
) -> Result<()> {
    require!(price_e8 > 0, LetchyError::InvalidOraclePrice);
    let now = Clock::get()?.unix_timestamp;
    require!(
        timestamp <= now.saturating_add(ORACLE_FUTURE_TOLERANCE_SECS),
        LetchyError::OracleTimestampInFuture
    );
    let vault = &mut ctx.accounts.vault;
    require!(
        timestamp >= vault.oracle_last_updated,
        LetchyError::OracleTimestampStale
    );
    require!(
        now.saturating_sub(timestamp) <= ctx.accounts.config.oracle_max_age_secs,
        LetchyError::StaleOraclePrice
    );
    vault.oracle_price_e8 = price_e8;
    vault.oracle_last_updated = timestamp;
    Ok(())
}

#[derive(Accounts)]
pub struct SetOracleAuthority<'info> {
    pub admin: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = admin @ LetchyError::UnauthorizedAdmin)]
    pub config: Box<Account<'info, ProtocolConfig>>,
    #[account(
        mut,
        seeds = [VAULT_SEED, vault.collateral_mint.as_ref(), vault.borrow_mint.as_ref()],
        bump = vault.bump
    )]
    pub vault: Box<Account<'info, RuneVault>>,
}

pub fn handle_set_oracle_authority(
    ctx: Context<SetOracleAuthority>,
    new_authority: Pubkey,
) -> Result<()> {
    ctx.accounts.vault.oracle_authority = new_authority;
    Ok(())
}

#[derive(Accounts)]
pub struct AccrueInterest<'info> {
    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Box<Account<'info, ProtocolConfig>>,
    #[account(
        mut,
        seeds = [VAULT_SEED, vault.collateral_mint.as_ref(), vault.borrow_mint.as_ref()],
        bump = vault.bump
    )]
    pub vault: Box<Account<'info, RuneVault>>,
}

/// Permissionless: accrue interest on a vault up to the current clock timestamp.
pub fn handle_accrue_interest(ctx: Context<AccrueInterest>) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let fee_bps = ctx.accounts.config.fee_bps;
    crate::accrue::accrue(&mut ctx.accounts.vault, fee_bps, now)?;
    Ok(())
}
