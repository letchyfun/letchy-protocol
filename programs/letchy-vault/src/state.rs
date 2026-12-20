use anchor_lang::prelude::*;

/// Global protocol configuration. PDA: ["config"].
#[account]
#[derive(InitSpace)]
pub struct ProtocolConfig {
    pub admin: Pubkey,
    /// Share of accrued borrow interest reserved for the protocol, in bps.
    pub fee_bps: u16,
    pub paused: bool,
    /// Maximum age of a vault oracle price, in seconds.
    pub oracle_max_age_secs: i64,
    /// Borrow-asset mints that vaults may be created against (WBTC, USDC).
    pub allowed_borrow_mints: [Pubkey; 2],
    pub vault_count: u64,
    pub bump: u8,
}

/// Isolated lending vault for one (collateral Rune, borrow asset) pair.
/// PDA: ["vault", collateral_mint, borrow_mint].
#[account]
#[derive(InitSpace)]
pub struct RuneVault {
    pub collateral_mint: Pubkey,
    pub borrow_mint: Pubkey,
    pub collateral_vault: Pubkey,
    pub liquidity_vault: Pubkey,
    pub collateral_decimals: u8,
    pub borrow_decimals: u8,

    pub max_ltv_bps: u16,
    pub liq_threshold_bps: u16,
    pub liq_bonus_bps: u16,
    /// Maximum total borrows, in borrow-asset base units.
    pub borrow_cap: u64,

    pub base_rate_bps: u16,
    pub kink_util_bps: u16,
    pub slope1_bps: u16,
    pub slope2_bps: u16,

    /// Borrow-asset claims of suppliers (supplied principal + supplier interest), base units.
    pub total_supplied: u64,
    /// Outstanding borrows including accrued interest, base units.
    pub total_borrowed: u64,
    pub total_supply_shares: u128,
    pub total_borrow_shares: u128,
    /// Interest reserved for the protocol, base units.
    pub protocol_reserves: u64,
    /// Cumulative borrow index, scaled by INDEX_SCALE.
    pub borrow_index: u128,
    pub last_accrual_ts: i64,

    /// Price of one whole collateral token denominated in borrow-asset base units, scaled by 1e8.
    pub oracle_price_e8: u128,
    pub oracle_last_updated: i64,
    pub oracle_authority: Pubkey,

    pub bump: u8,
    pub collateral_vault_bump: u8,
    pub liquidity_vault_bump: u8,
}

/// Per-user position in one vault. PDA: ["position", vault, owner].
#[account]
#[derive(InitSpace)]
pub struct UserPosition {
    pub vault: Pubkey,
    pub owner: Pubkey,
    /// Collateral deposited, in collateral base units.
    pub collateral_amount: u64,
    pub borrow_shares: u128,
    pub supply_shares: u128,
    pub bump: u8,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug, InitSpace)]
pub struct VaultParams {
    pub max_ltv_bps: u16,
    pub liq_threshold_bps: u16,
    pub liq_bonus_bps: u16,
    pub borrow_cap: u64,
    pub base_rate_bps: u16,
    pub kink_util_bps: u16,
    pub slope1_bps: u16,
    pub slope2_bps: u16,
}
