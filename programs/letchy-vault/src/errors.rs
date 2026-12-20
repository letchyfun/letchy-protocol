use anchor_lang::prelude::*;

#[error_code]
pub enum LetchyError {
    #[msg("Protocol is paused")]
    ProtocolPaused,
    #[msg("Signer is not the protocol admin")]
    UnauthorizedAdmin,
    #[msg("Signer is not the vault oracle authority")]
    UnauthorizedOracle,
    #[msg("Invalid fee: exceeds maximum")]
    InvalidFee,
    #[msg("Invalid oracle max age")]
    InvalidOracleMaxAge,
    #[msg("Collateral mint and borrow mint must differ")]
    SameMint,
    #[msg("Borrow mint is not on the allowed list (WBTC, USDC)")]
    BorrowMintNotAllowed,
    #[msg("Collateral token program does not match collateral mint owner")]
    CollateralTokenProgramMismatch,
    #[msg("Borrow token program does not match borrow mint owner")]
    BorrowTokenProgramMismatch,
    #[msg("Invalid risk parameters: require 0 < max_ltv < liq_threshold < 10000")]
    InvalidRiskParameters,
    #[msg("Invalid liquidation bonus")]
    InvalidLiquidationBonus,
    #[msg("Liquidation threshold plus bonus must not exceed 100%")]
    BonusExceedsThreshold,
    #[msg("Invalid interest rate model parameters")]
    InvalidRateModel,
    #[msg("Borrow cap must be greater than zero")]
    InvalidBorrowCap,
    #[msg("Amount must be greater than zero")]
    ZeroAmount,
    #[msg("Oracle price must be greater than zero")]
    InvalidOraclePrice,
    #[msg("Oracle timestamp is in the future")]
    OracleTimestampInFuture,
    #[msg("Oracle timestamp is older than the stored price")]
    OracleTimestampStale,
    #[msg("Oracle price is stale")]
    StaleOraclePrice,
    #[msg("Oracle price has not been set")]
    OraclePriceNotSet,
    #[msg("Insufficient available liquidity")]
    InsufficientLiquidity,
    #[msg("Insufficient shares or balance")]
    InsufficientBalance,
    #[msg("Withdrawal exceeds available liquidity")]
    WithdrawExceedsLiquidity,
    #[msg("Position would be unhealthy: health factor below 1.0 or LTV above max")]
    UnhealthyPosition,
    #[msg("Borrow cap exceeded")]
    BorrowCapExceeded,
    #[msg("Position has no debt")]
    NoDebt,
    #[msg("Position is healthy and cannot be liquidated")]
    PositionHealthy,
    #[msg("Amount too small to mint or burn shares")]
    DustAmount,
    #[msg("Math overflow")]
    MathOverflow,
    #[msg("Division by zero")]
    DivisionByZero,
}
