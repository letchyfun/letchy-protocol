use anchor_lang::prelude::*;

#[constant]
pub const CONFIG_SEED: &[u8] = b"config";
#[constant]
pub const VAULT_SEED: &[u8] = b"vault";
#[constant]
pub const COLLATERAL_VAULT_SEED: &[u8] = b"collateral_vault";
#[constant]
pub const LIQUIDITY_VAULT_SEED: &[u8] = b"liquidity_vault";
#[constant]
pub const POSITION_SEED: &[u8] = b"position";

pub const BPS_DENOMINATOR: u128 = 10_000;
/// Fixed-point scale for the borrow index (1e12).
pub const INDEX_SCALE: u128 = 1_000_000_000_000;
/// Scale of `oracle_price_e8` (1e8).
pub const PRICE_SCALE: u128 = 100_000_000;
pub const SECONDS_PER_YEAR: u128 = 31_536_000;

/// Default maximum age of an oracle price before risk-increasing actions are rejected.
pub const DEFAULT_ORACLE_MAX_AGE_SECS: i64 = 300;
pub const MIN_ORACLE_MAX_AGE_SECS: i64 = 10;
pub const MAX_ORACLE_MAX_AGE_SECS: i64 = 86_400;
/// Prices timestamped further in the future than this are rejected.
pub const ORACLE_FUTURE_TOLERANCE_SECS: i64 = 60;

/// Upper bound on protocol fee taken from accrued interest (50%).
pub const MAX_FEE_BPS: u16 = 5_000;
/// Upper bound on the borrow rate at 100% utilization (1000% APR).
pub const MAX_RATE_BPS: u32 = 100_000;
/// Upper bound on the liquidation bonus (25%).
pub const MAX_LIQ_BONUS_BPS: u16 = 2_500;
