//! Letchy: isolated per-Rune lending vaults on Solana.
//!
//! Each vault is keyed by a (collateral mint, borrow mint) pair and holds its own
//! collateral and liquidity token accounts. Positions, risk parameters, interest
//! accounting and oracle prices are scoped to a single vault, so bad debt in one
//! vault cannot affect another.

pub mod accrue;
pub mod constants;
pub mod errors;
pub mod instructions;
pub mod math;
pub mod state;

use anchor_lang::prelude::*;

pub use constants::*;
pub use errors::*;
pub use instructions::*;
pub use state::*;

declare_id!("DWKTJQp8DFzUGwVdJooZJeWRNYhwyiJdcwLYXzpYXT6k");

#[program]
pub mod letchy_vault {
    use super::*;

    pub fn initialize_protocol(
        ctx: Context<InitializeProtocol>,
        fee_bps: u16,
        oracle_max_age_secs: i64,
        allowed_borrow_mints: [Pubkey; 2],
    ) -> Result<()> {
        instructions::admin::handle_initialize_protocol(
            ctx,
            fee_bps,
            oracle_max_age_secs,
            allowed_borrow_mints,
        )
    }

    pub fn set_paused(ctx: Context<AdminConfig>, paused: bool) -> Result<()> {
        instructions::admin::handle_set_paused(ctx, paused)
    }

    pub fn set_fee_bps(ctx: Context<AdminConfig>, fee_bps: u16) -> Result<()> {
        instructions::admin::handle_set_fee_bps(ctx, fee_bps)
    }

    pub fn create_rune_vault(
        ctx: Context<CreateRuneVault>,
        params: VaultParams,
        oracle_authority: Pubkey,
    ) -> Result<()> {
        instructions::admin::handle_create_rune_vault(ctx, params, oracle_authority)
    }

    pub fn update_vault_params(ctx: Context<UpdateVaultParams>, params: VaultParams) -> Result<()> {
        instructions::admin::handle_update_vault_params(ctx, params)
    }

    pub fn collect_reserves(ctx: Context<CollectReserves>, amount: u64) -> Result<()> {
        instructions::admin::handle_collect_reserves(ctx, amount)
    }

    pub fn set_oracle_authority(
        ctx: Context<SetOracleAuthority>,
        new_authority: Pubkey,
    ) -> Result<()> {
        instructions::oracle::handle_set_oracle_authority(ctx, new_authority)
    }

    pub fn update_oracle_price(
        ctx: Context<UpdateOraclePrice>,
        price_e8: u128,
        timestamp: i64,
    ) -> Result<()> {
        instructions::oracle::handle_update_oracle_price(ctx, price_e8, timestamp)
    }

    pub fn accrue_interest(ctx: Context<AccrueInterest>) -> Result<()> {
        instructions::oracle::handle_accrue_interest(ctx)
    }

    pub fn supply_liquidity(ctx: Context<SupplyLiquidity>, amount: u64) -> Result<()> {
        instructions::liquidity::handle_supply_liquidity(ctx, amount)
    }

    pub fn withdraw_liquidity(ctx: Context<WithdrawLiquidity>, amount: u64) -> Result<()> {
        instructions::liquidity::handle_withdraw_liquidity(ctx, amount)
    }

    pub fn deposit_collateral(ctx: Context<DepositCollateral>, amount: u64) -> Result<()> {
        instructions::collateral::handle_deposit_collateral(ctx, amount)
    }

    pub fn withdraw_collateral(ctx: Context<WithdrawCollateral>, amount: u64) -> Result<()> {
        instructions::collateral::handle_withdraw_collateral(ctx, amount)
    }

    pub fn borrow(ctx: Context<Borrow>, amount: u64) -> Result<()> {
        instructions::borrow::handle_borrow(ctx, amount)
    }

    pub fn repay(ctx: Context<Repay>, amount: u64) -> Result<()> {
        instructions::borrow::handle_repay(ctx, amount).map(|_| ())
    }

    pub fn liquidate(ctx: Context<Liquidate>, repay_amount: u64) -> Result<()> {
        instructions::liquidate::handle_liquidate(ctx, repay_amount)
    }
}
