use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};

use crate::constants::*;
use crate::errors::LetchyError;
use crate::math::{self, ParamError};
use crate::state::{ProtocolConfig, RuneVault, VaultParams};

#[derive(Accounts)]
pub struct InitializeProtocol<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(
        init,
        payer = admin,
        space = 8 + ProtocolConfig::INIT_SPACE,
        seeds = [CONFIG_SEED],
        bump
    )]
    pub config: Box<Account<'info, ProtocolConfig>>,
    pub system_program: Program<'info, System>,
}

pub fn handle_initialize_protocol(
    ctx: Context<InitializeProtocol>,
    fee_bps: u16,
    oracle_max_age_secs: i64,
    allowed_borrow_mints: [Pubkey; 2],
) -> Result<()> {
    require!(fee_bps <= MAX_FEE_BPS, LetchyError::InvalidFee);
    require!(
        (MIN_ORACLE_MAX_AGE_SECS..=MAX_ORACLE_MAX_AGE_SECS).contains(&oracle_max_age_secs),
        LetchyError::InvalidOracleMaxAge
    );
    let config = &mut ctx.accounts.config;
    config.admin = ctx.accounts.admin.key();
    config.fee_bps = fee_bps;
    config.paused = false;
    config.oracle_max_age_secs = oracle_max_age_secs;
    config.allowed_borrow_mints = allowed_borrow_mints;
    config.vault_count = 0;
    config.bump = ctx.bumps.config;
    Ok(())
}

#[derive(Accounts)]
pub struct AdminConfig<'info> {
    pub admin: Signer<'info>,
    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump, has_one = admin @ LetchyError::UnauthorizedAdmin)]
    pub config: Box<Account<'info, ProtocolConfig>>,
}

pub fn handle_set_paused(ctx: Context<AdminConfig>, paused: bool) -> Result<()> {
    ctx.accounts.config.paused = paused;
    Ok(())
}

pub fn handle_set_fee_bps(ctx: Context<AdminConfig>, fee_bps: u16) -> Result<()> {
    require!(fee_bps <= MAX_FEE_BPS, LetchyError::InvalidFee);
    ctx.accounts.config.fee_bps = fee_bps;
    Ok(())
}

#[derive(Accounts)]
pub struct CreateRuneVault<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = admin @ LetchyError::UnauthorizedAdmin
    )]
    pub config: Box<Account<'info, ProtocolConfig>>,

    pub collateral_mint: Box<InterfaceAccount<'info, Mint>>,
    pub borrow_mint: Box<InterfaceAccount<'info, Mint>>,

    #[account(
        init,
        payer = admin,
        space = 8 + RuneVault::INIT_SPACE,
        seeds = [VAULT_SEED, collateral_mint.key().as_ref(), borrow_mint.key().as_ref()],
        bump
    )]
    pub vault: Box<Account<'info, RuneVault>>,

    #[account(
        init,
        payer = admin,
        seeds = [COLLATERAL_VAULT_SEED, vault.key().as_ref()],
        bump,
        token::mint = collateral_mint,
        token::authority = vault,
        token::token_program = collateral_token_program,
    )]
    pub collateral_vault: Box<InterfaceAccount<'info, TokenAccount>>,

    #[account(
        init,
        payer = admin,
        seeds = [LIQUIDITY_VAULT_SEED, vault.key().as_ref()],
        bump,
        token::mint = borrow_mint,
        token::authority = vault,
        token::token_program = borrow_token_program,
    )]
    pub liquidity_vault: Box<InterfaceAccount<'info, TokenAccount>>,

    /// CHECK: becomes the vault's oracle authority; stored only.
    pub oracle_authority: UncheckedAccount<'info>,

    pub collateral_token_program: Interface<'info, TokenInterface>,
    pub borrow_token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

pub fn handle_create_rune_vault(
    ctx: Context<CreateRuneVault>,
    params: VaultParams,
    oracle_authority: Pubkey,
) -> Result<()> {
    let collateral_mint = ctx.accounts.collateral_mint.key();
    let borrow_mint = ctx.accounts.borrow_mint.key();
    require_keys_neq!(collateral_mint, borrow_mint, LetchyError::SameMint);
    require!(
        ctx.accounts
            .config
            .allowed_borrow_mints
            .contains(&borrow_mint),
        LetchyError::BorrowMintNotAllowed
    );
    require_keys_eq!(
        *ctx.accounts.collateral_mint.to_account_info().owner,
        ctx.accounts.collateral_token_program.key(),
        LetchyError::CollateralTokenProgramMismatch
    );
    require_keys_eq!(
        *ctx.accounts.borrow_mint.to_account_info().owner,
        ctx.accounts.borrow_token_program.key(),
        LetchyError::BorrowTokenProgramMismatch
    );

    math::validate_vault_params(
        params.max_ltv_bps,
        params.liq_threshold_bps,
        params.liq_bonus_bps,
        params.borrow_cap,
        params.base_rate_bps,
        params.kink_util_bps,
        params.slope1_bps,
        params.slope2_bps,
    )
    .map_err(|e| match e {
        ParamError::Risk => LetchyError::InvalidRiskParameters,
        ParamError::Bonus => LetchyError::InvalidLiquidationBonus,
        ParamError::BonusExceedsThreshold => LetchyError::BonusExceedsThreshold,
        ParamError::BorrowCap => LetchyError::InvalidBorrowCap,
        ParamError::RateModel => LetchyError::InvalidRateModel,
    })?;

    let now = Clock::get()?.unix_timestamp;
    let vault = &mut ctx.accounts.vault;
    vault.collateral_mint = collateral_mint;
    vault.borrow_mint = borrow_mint;
    vault.collateral_vault = ctx.accounts.collateral_vault.key();
    vault.liquidity_vault = ctx.accounts.liquidity_vault.key();
    vault.collateral_decimals = ctx.accounts.collateral_mint.decimals;
    vault.borrow_decimals = ctx.accounts.borrow_mint.decimals;
    vault.max_ltv_bps = params.max_ltv_bps;
    vault.liq_threshold_bps = params.liq_threshold_bps;
    vault.liq_bonus_bps = params.liq_bonus_bps;
    vault.borrow_cap = params.borrow_cap;
    vault.base_rate_bps = params.base_rate_bps;
    vault.kink_util_bps = params.kink_util_bps;
    vault.slope1_bps = params.slope1_bps;
    vault.slope2_bps = params.slope2_bps;
    vault.total_supplied = 0;
    vault.total_borrowed = 0;
    vault.total_supply_shares = 0;
    vault.total_borrow_shares = 0;
    vault.protocol_reserves = 0;
    vault.borrow_index = INDEX_SCALE;
    vault.last_accrual_ts = now;
    vault.oracle_price_e8 = 0;
    vault.oracle_last_updated = 0;
    vault.oracle_authority = oracle_authority;
    vault.bump = ctx.bumps.vault;
    vault.collateral_vault_bump = ctx.bumps.collateral_vault;
    vault.liquidity_vault_bump = ctx.bumps.liquidity_vault;

    let config = &mut ctx.accounts.config;
    config.vault_count = config.vault_count.saturating_add(1);
    Ok(())
}

#[derive(Accounts)]
pub struct UpdateVaultParams<'info> {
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

/// Update risk, cap and rate parameters of a vault. Accrues interest under the old
/// rate model first.
pub fn handle_update_vault_params(
    ctx: Context<UpdateVaultParams>,
    params: VaultParams,
) -> Result<()> {
    math::validate_vault_params(
        params.max_ltv_bps,
        params.liq_threshold_bps,
        params.liq_bonus_bps,
        params.borrow_cap,
        params.base_rate_bps,
        params.kink_util_bps,
        params.slope1_bps,
        params.slope2_bps,
    )
    .map_err(|e| match e {
        ParamError::Risk => LetchyError::InvalidRiskParameters,
        ParamError::Bonus => LetchyError::InvalidLiquidationBonus,
        ParamError::BonusExceedsThreshold => LetchyError::BonusExceedsThreshold,
        ParamError::BorrowCap => LetchyError::InvalidBorrowCap,
        ParamError::RateModel => LetchyError::InvalidRateModel,
    })?;
    let fee_bps = ctx.accounts.config.fee_bps;
    let now = Clock::get()?.unix_timestamp;
    let vault = &mut ctx.accounts.vault;
    crate::accrue::accrue(vault, fee_bps, now)?;
    vault.max_ltv_bps = params.max_ltv_bps;
    vault.liq_threshold_bps = params.liq_threshold_bps;
    vault.liq_bonus_bps = params.liq_bonus_bps;
    vault.borrow_cap = params.borrow_cap;
    vault.base_rate_bps = params.base_rate_bps;
    vault.kink_util_bps = params.kink_util_bps;
    vault.slope1_bps = params.slope1_bps;
    vault.slope2_bps = params.slope2_bps;
    Ok(())
}

#[derive(Accounts)]
pub struct CollectReserves<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = admin @ LetchyError::UnauthorizedAdmin)]
    pub config: Box<Account<'info, ProtocolConfig>>,
    #[account(
        seeds = [VAULT_SEED, vault.collateral_mint.as_ref(), vault.borrow_mint.as_ref()],
        bump = vault.bump,
        has_one = borrow_mint,
        has_one = liquidity_vault,
    )]
    pub vault: Box<Account<'info, RuneVault>>,
    pub borrow_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub liquidity_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = borrow_mint, token::token_program = borrow_token_program)]
    pub recipient: Box<InterfaceAccount<'info, TokenAccount>>,
    pub borrow_token_program: Interface<'info, TokenInterface>,
}

/// Withdraw accrued protocol reserves from a vault's liquidity account.
pub fn handle_collect_reserves(ctx: Context<CollectReserves>, amount: u64) -> Result<()> {
    require!(amount > 0, LetchyError::ZeroAmount);
    let vault = &mut ctx.accounts.vault;
    require!(
        amount <= vault.protocol_reserves,
        LetchyError::InsufficientBalance
    );

    let seed_data = crate::accrue::VaultSignerSeeds::new(vault);
    let seeds = seed_data.seeds();
    let signer = &[&seeds[..]];
    anchor_spl::token_interface::transfer_checked(
        CpiContext::new_with_signer(
            ctx.accounts.borrow_token_program.key(),
            anchor_spl::token_interface::TransferChecked {
                from: ctx.accounts.liquidity_vault.to_account_info(),
                mint: ctx.accounts.borrow_mint.to_account_info(),
                to: ctx.accounts.recipient.to_account_info(),
                authority: vault.to_account_info(),
            },
            signer,
        ),
        amount,
        ctx.accounts.borrow_mint.decimals,
    )?;
    vault.protocol_reserves -= amount;
    Ok(())
}
