use anchor_lang::prelude::*;

use crate::errors::LetchyError;
use crate::math;
use crate::state::{ProtocolConfig, RuneVault};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccrualResult {
    pub elapsed_secs: i64,
    pub utilization_bps: u64,
    pub borrow_rate_bps: u64,
    pub interest: u64,
    pub protocol_fee: u64,
}

/// Accrue interest on `vault` up to `now`.
///
/// Interest = total_borrowed * borrow_rate(utilization) * elapsed / year.
/// The protocol fee share is added to `protocol_reserves`; the remainder is added to
/// `total_supplied`. The borrow index grows in proportion to total borrows.
pub fn accrue(vault: &mut RuneVault, fee_bps: u16, now: i64) -> Result<AccrualResult> {
    let elapsed = now.saturating_sub(vault.last_accrual_ts);
    let util = math::utilization_bps(vault.total_borrowed, vault.total_supplied)
        .ok_or(LetchyError::MathOverflow)?;
    let rate = math::borrow_rate_bps(
        util,
        vault.base_rate_bps,
        vault.kink_util_bps,
        vault.slope1_bps,
        vault.slope2_bps,
    )
    .ok_or(LetchyError::MathOverflow)?;

    let mut result = AccrualResult {
        elapsed_secs: elapsed.max(0),
        utilization_bps: util,
        borrow_rate_bps: rate,
        interest: 0,
        protocol_fee: 0,
    };

    if elapsed <= 0 {
        return Ok(result);
    }

    let interest = math::accrued_interest(vault.total_borrowed, rate, elapsed)
        .ok_or(LetchyError::MathOverflow)?;

    if interest > 0 {
        let (to_suppliers, fee) =
            math::split_interest(interest, fee_bps).ok_or(LetchyError::MathOverflow)?;
        let new_index = math::next_borrow_index(vault.borrow_index, vault.total_borrowed, interest)
            .ok_or(LetchyError::MathOverflow)?;

        vault.total_borrowed = vault
            .total_borrowed
            .checked_add(interest)
            .ok_or(LetchyError::MathOverflow)?;
        vault.total_supplied = vault
            .total_supplied
            .checked_add(to_suppliers)
            .ok_or(LetchyError::MathOverflow)?;
        vault.protocol_reserves = vault
            .protocol_reserves
            .checked_add(fee)
            .ok_or(LetchyError::MathOverflow)?;
        vault.borrow_index = new_index;

        result.interest = interest;
        result.protocol_fee = fee;
    }

    vault.last_accrual_ts = now;
    Ok(result)
}

/// Oracle price if it is set and no older than the configured max age.
pub fn fresh_price(vault: &RuneVault, config: &ProtocolConfig, now: i64) -> Result<u128> {
    require!(vault.oracle_price_e8 > 0, LetchyError::OraclePriceNotSet);
    let age = now.saturating_sub(vault.oracle_last_updated);
    require!(
        age <= config.oracle_max_age_secs,
        LetchyError::StaleOraclePrice
    );
    Ok(vault.oracle_price_e8)
}

/// Current debt of a position, rounded up.
pub fn position_debt(borrow_shares: u128, vault: &RuneVault) -> Result<u64> {
    math::debt_from_shares(borrow_shares, vault.borrow_index).ok_or(LetchyError::MathOverflow.into())
}

pub fn collateral_value(amount: u64, price_e8: u128, vault: &RuneVault) -> Result<u128> {
    math::collateral_value(amount, price_e8, vault.collateral_decimals)
        .ok_or(LetchyError::MathOverflow.into())
}

/// Owned seed components for signing vault-controlled token transfers.
pub struct VaultSignerSeeds {
    pub collateral_mint: Pubkey,
    pub borrow_mint: Pubkey,
    pub bump: [u8; 1],
}

impl VaultSignerSeeds {
    pub fn new(vault: &crate::state::RuneVault) -> Self {
        Self {
            collateral_mint: vault.collateral_mint,
            borrow_mint: vault.borrow_mint,
            bump: [vault.bump],
        }
    }

    pub fn seeds(&self) -> [&[u8]; 4] {
        [
            crate::constants::VAULT_SEED,
            self.collateral_mint.as_ref(),
            self.borrow_mint.as_ref(),
            &self.bump,
        ]
    }
}
