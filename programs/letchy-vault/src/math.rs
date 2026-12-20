//! Pure fixed-point math shared by the instruction handlers.
//!
//! Every function uses checked `u128` arithmetic and returns `None` on overflow,
//! division by zero, or a result that does not fit the output type.

use crate::constants::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Round {
    Down,
    Up,
}

pub fn mul_div(a: u128, b: u128, d: u128, round: Round) -> Option<u128> {
    if d == 0 {
        return None;
    }
    let prod = a.checked_mul(b)?;
    let q = prod / d;
    let r = prod % d;
    match round {
        Round::Down => Some(q),
        Round::Up => {
            if r == 0 {
                Some(q)
            } else {
                q.checked_add(1)
            }
        }
    }
}

pub fn to_u64(v: u128) -> Option<u64> {
    u64::try_from(v).ok()
}

/// Utilization in bps: borrowed / supplied, capped at 10_000.
pub fn utilization_bps(total_borrowed: u64, total_supplied: u64) -> Option<u64> {
    if total_supplied == 0 {
        return Some(0);
    }
    let u = mul_div(
        total_borrowed as u128,
        BPS_DENOMINATOR,
        total_supplied as u128,
        Round::Down,
    )?;
    Some(u.min(BPS_DENOMINATOR) as u64)
}

/// Kinked borrow rate (annual, bps).
///
/// ```text
/// U <= kink:  base + slope1 * U / kink
/// U >  kink:  base + slope1 + slope2 * (U - kink) / (1 - kink)
/// ```
pub fn borrow_rate_bps(
    util_bps: u64,
    base_rate_bps: u16,
    kink_util_bps: u16,
    slope1_bps: u16,
    slope2_bps: u16,
) -> Option<u64> {
    let kink = kink_util_bps as u128;
    if kink == 0 || kink >= BPS_DENOMINATOR {
        return None;
    }
    let u = (util_bps as u128).min(BPS_DENOMINATOR);
    let base = base_rate_bps as u128;
    let rate = if u <= kink {
        base.checked_add(mul_div(slope1_bps as u128, u, kink, Round::Down)?)?
    } else {
        let excess = mul_div(
            slope2_bps as u128,
            u - kink,
            BPS_DENOMINATOR - kink,
            Round::Down,
        )?;
        base.checked_add(slope1_bps as u128)?.checked_add(excess)?
    };
    u64::try_from(rate).ok()
}

/// Supply rate (annual, bps) = borrow_rate * utilization * (1 - fee).
pub fn supply_rate_bps(borrow_rate_bps: u64, util_bps: u64, fee_bps: u16) -> Option<u64> {
    let gross = mul_div(
        borrow_rate_bps as u128,
        (util_bps as u128).min(BPS_DENOMINATOR),
        BPS_DENOMINATOR,
        Round::Down,
    )?;
    let net = mul_div(
        gross,
        BPS_DENOMINATOR.checked_sub(fee_bps as u128)?,
        BPS_DENOMINATOR,
        Round::Down,
    )?;
    Some(net as u64)
}

/// Linear interest accrued over `elapsed_secs` at `rate_bps`:
/// borrowed * rate * elapsed / (10_000 * SECONDS_PER_YEAR), rounded down.
pub fn accrued_interest(total_borrowed: u64, rate_bps: u64, elapsed_secs: i64) -> Option<u64> {
    if elapsed_secs <= 0 || total_borrowed == 0 || rate_bps == 0 {
        return Some(0);
    }
    let numerator_b = (rate_bps as u128).checked_mul(elapsed_secs as u128)?;
    let denom = BPS_DENOMINATOR.checked_mul(SECONDS_PER_YEAR)?;
    to_u64(mul_div(
        total_borrowed as u128,
        numerator_b,
        denom,
        Round::Down,
    )?)
}

/// Split accrued interest into (supplier share, protocol fee share).
pub fn split_interest(interest: u64, fee_bps: u16) -> Option<(u64, u64)> {
    let fee = to_u64(mul_div(
        interest as u128,
        fee_bps as u128,
        BPS_DENOMINATOR,
        Round::Down,
    )?)?;
    Some((interest.checked_sub(fee)?, fee))
}

/// New borrow index after interest: index * (borrowed + interest) / borrowed.
pub fn next_borrow_index(index: u128, total_borrowed: u64, interest: u64) -> Option<u128> {
    if total_borrowed == 0 || interest == 0 {
        return Some(index);
    }
    mul_div(
        index,
        (total_borrowed as u128).checked_add(interest as u128)?,
        total_borrowed as u128,
        Round::Down,
    )
}

/// Debt owed by `shares` at `index`, rounded up.
pub fn debt_from_shares(shares: u128, index: u128) -> Option<u64> {
    to_u64(mul_div(shares, index, INDEX_SCALE, Round::Up)?)
}

/// Borrow shares minted for `amount`, rounded up (debt never understated).
pub fn borrow_shares_for_amount(amount: u64, index: u128) -> Option<u128> {
    mul_div(amount as u128, INDEX_SCALE, index, Round::Up)
}

/// Borrow shares burned for a repayment of `amount`, rounded down.
pub fn repay_shares_for_amount(amount: u64, index: u128) -> Option<u128> {
    mul_div(amount as u128, INDEX_SCALE, index, Round::Down)
}

/// Supply shares minted for a deposit of `amount`, rounded down.
pub fn supply_shares_for_deposit(
    amount: u64,
    total_supply_shares: u128,
    total_supplied: u64,
) -> Option<u128> {
    if total_supply_shares == 0 || total_supplied == 0 {
        return Some(amount as u128);
    }
    mul_div(
        amount as u128,
        total_supply_shares,
        total_supplied as u128,
        Round::Down,
    )
}

/// Borrow assets redeemable for `shares`, rounded down.
pub fn assets_for_supply_shares(
    shares: u128,
    total_supply_shares: u128,
    total_supplied: u64,
) -> Option<u64> {
    if total_supply_shares == 0 {
        return Some(0);
    }
    to_u64(mul_div(
        shares,
        total_supplied as u128,
        total_supply_shares,
        Round::Down,
    )?)
}

/// Supply shares burned to withdraw `amount`, rounded up.
pub fn supply_shares_for_withdraw(
    amount: u64,
    total_supply_shares: u128,
    total_supplied: u64,
) -> Option<u128> {
    if total_supplied == 0 {
        return None;
    }
    mul_div(
        amount as u128,
        total_supply_shares,
        total_supplied as u128,
        Round::Up,
    )
}

pub fn pow10(decimals: u8) -> Option<u128> {
    10u128.checked_pow(decimals as u32)
}

/// Value of `collateral_amount` (collateral base units) in borrow-asset base units, rounded down.
///
/// price_e8 = price of one whole collateral token in borrow-asset base units * 1e8.
pub fn collateral_value(
    collateral_amount: u64,
    price_e8: u128,
    collateral_decimals: u8,
) -> Option<u128> {
    let denom = pow10(collateral_decimals)?.checked_mul(PRICE_SCALE)?;
    mul_div(collateral_amount as u128, price_e8, denom, Round::Down)
}

/// Current loan-to-value in bps, rounded up. `None` if there is debt and no collateral value.
pub fn ltv_bps(debt: u64, collateral_value: u128) -> Option<u64> {
    if debt == 0 {
        return Some(0);
    }
    if collateral_value == 0 {
        return None;
    }
    u64::try_from(mul_div(
        debt as u128,
        BPS_DENOMINATOR,
        collateral_value,
        Round::Up,
    )?)
    .ok()
}

/// Health factor scaled by 10_000 (10_000 == 1.0), rounded down.
/// Returns `u128::MAX` when there is no debt.
pub fn health_factor_e4(collateral_value: u128, liq_threshold_bps: u16, debt: u64) -> Option<u128> {
    if debt == 0 {
        return Some(u128::MAX);
    }
    mul_div(
        collateral_value,
        liq_threshold_bps as u128,
        debt as u128,
        Round::Down,
    )
}

/// Healthy when collateral_value * liq_threshold >= debt * 10_000.
pub fn is_healthy(collateral_value: u128, liq_threshold_bps: u16, debt: u64) -> Option<bool> {
    let lhs = collateral_value.checked_mul(liq_threshold_bps as u128)?;
    let rhs = (debt as u128).checked_mul(BPS_DENOMINATOR)?;
    Some(lhs >= rhs)
}

/// Within borrow limit when collateral_value * max_ltv >= debt * 10_000.
pub fn within_max_ltv(collateral_value: u128, max_ltv_bps: u16, debt: u64) -> Option<bool> {
    is_healthy(collateral_value, max_ltv_bps, debt)
}

/// Maximum additional borrow allowed: collateral_value * max_ltv / 10_000 - debt.
pub fn max_borrow_remaining(collateral_value: u128, max_ltv_bps: u16, debt: u64) -> Option<u64> {
    let max_debt = mul_div(
        collateral_value,
        max_ltv_bps as u128,
        BPS_DENOMINATOR,
        Round::Down,
    )?;
    to_u64(max_debt.saturating_sub(debt as u128))
}

/// Collateral price (borrow base units per whole collateral token, e8) at which the
/// position reaches health factor 1.0.
pub fn liquidation_price_e8(
    debt: u64,
    collateral_amount: u64,
    collateral_decimals: u8,
    liq_threshold_bps: u16,
) -> Option<u128> {
    if debt == 0 {
        return Some(0);
    }
    if collateral_amount == 0 || liq_threshold_bps == 0 {
        return None;
    }
    // price = debt * 10_000 * 10^dec * 1e8 / (collateral_amount * liq_threshold)
    let num_scale = BPS_DENOMINATOR
        .checked_mul(pow10(collateral_decimals)?)?
        .checked_mul(PRICE_SCALE)?;
    let denom = (collateral_amount as u128).checked_mul(liq_threshold_bps as u128)?;
    mul_div(debt as u128, num_scale, denom, Round::Up)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiquidationQuote {
    /// Debt repaid by the liquidator, borrow-asset base units.
    pub repay_amount: u64,
    /// Collateral seized for the liquidator, collateral base units.
    pub seize_amount: u64,
}

/// Collateral seized for repaying `repay_amount`:
/// seize = repay * 10^dec * 1e8 / price * (1 + bonus), rounded down.
/// If the seize would exceed the position's collateral, all collateral is seized and
/// the repayment is reduced proportionally so the liquidator still pays full value.
pub fn liquidation_quote(
    repay_amount: u64,
    position_debt: u64,
    position_collateral: u64,
    price_e8: u128,
    collateral_decimals: u8,
    liq_bonus_bps: u16,
) -> Option<LiquidationQuote> {
    if price_e8 == 0 {
        return None;
    }
    let repay = repay_amount.min(position_debt);
    let unit = pow10(collateral_decimals)?.checked_mul(PRICE_SCALE)?;
    let bonus_factor = BPS_DENOMINATOR.checked_add(liq_bonus_bps as u128)?;

    // collateral equivalent of repay, in collateral base units
    let base = mul_div(repay as u128, unit, price_e8, Round::Down)?;
    let seize = mul_div(base, bonus_factor, BPS_DENOMINATOR, Round::Down)?;

    if seize <= position_collateral as u128 {
        return Some(LiquidationQuote {
            repay_amount: repay,
            seize_amount: seize as u64,
        });
    }

    // Cap at available collateral; repay = collateral * price / unit / (1 + bonus)
    let collateral_value_units = mul_div(position_collateral as u128, price_e8, unit, Round::Down)?;
    let adjusted_repay = mul_div(
        collateral_value_units,
        BPS_DENOMINATOR,
        bonus_factor,
        Round::Down,
    )?
    .min(position_debt as u128);
    Some(LiquidationQuote {
        repay_amount: to_u64(adjusted_repay)?,
        seize_amount: position_collateral,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamError {
    Risk,
    Bonus,
    BonusExceedsThreshold,
    BorrowCap,
    RateModel,
}

/// Validate vault risk and rate parameters.
#[allow(clippy::too_many_arguments)]
pub fn validate_vault_params(
    max_ltv_bps: u16,
    liq_threshold_bps: u16,
    liq_bonus_bps: u16,
    borrow_cap: u64,
    base_rate_bps: u16,
    kink_util_bps: u16,
    slope1_bps: u16,
    slope2_bps: u16,
) -> Result<(), ParamError> {
    if max_ltv_bps == 0 || max_ltv_bps >= liq_threshold_bps || liq_threshold_bps >= 10_000 {
        return Err(ParamError::Risk);
    }
    if liq_bonus_bps > MAX_LIQ_BONUS_BPS {
        return Err(ParamError::Bonus);
    }
    // At the liquidation threshold the position's collateral is worth debt / threshold.
    // Require (1 + bonus) * threshold <= 1 so a liquidation at the threshold is fully covered.
    if (liq_threshold_bps as u32) * (10_000 + liq_bonus_bps as u32) > 100_000_000 {
        return Err(ParamError::BonusExceedsThreshold);
    }
    if borrow_cap == 0 {
        return Err(ParamError::BorrowCap);
    }
    if kink_util_bps == 0 || kink_util_bps >= 10_000 {
        return Err(ParamError::RateModel);
    }
    let max_rate = base_rate_bps as u32 + slope1_bps as u32 + slope2_bps as u32;
    if max_rate > MAX_RATE_BPS {
        return Err(ParamError::RateModel);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Rate model used by the Letchy markets: base 2%, slope1 10%, kink 80%, slope2 60%.
    const BASE: u16 = 200;
    const KINK: u16 = 8_000;
    const S1: u16 = 1_000;
    const S2: u16 = 6_000;

    #[test]
    fn kinked_rate_curve_points() {
        assert_eq!(borrow_rate_bps(0, BASE, KINK, S1, S2), Some(200));
        assert_eq!(borrow_rate_bps(4_000, BASE, KINK, S1, S2), Some(700));
        assert_eq!(borrow_rate_bps(8_000, BASE, KINK, S1, S2), Some(1_200));
        // halfway up the steep segment: 12% + 60% * 0.5 = 42%
        assert_eq!(borrow_rate_bps(9_000, BASE, KINK, S1, S2), Some(4_200));
        assert_eq!(borrow_rate_bps(10_000, BASE, KINK, S1, S2), Some(7_200));
        // utilization above 100% is capped at the 100% rate
        assert_eq!(borrow_rate_bps(12_000, BASE, KINK, S1, S2), Some(7_200));
    }

    #[test]
    fn kinked_rate_is_monotonic() {
        let mut prev = 0;
        for u in 0..=10_000u64 {
            let r = borrow_rate_bps(u, BASE, KINK, S1, S2).unwrap();
            assert!(r >= prev);
            prev = r;
        }
    }

    #[test]
    fn kinked_rate_rejects_bad_kink() {
        assert_eq!(borrow_rate_bps(100, BASE, 0, S1, S2), None);
        assert_eq!(borrow_rate_bps(100, BASE, 10_000, S1, S2), None);
    }

    #[test]
    fn utilization() {
        assert_eq!(utilization_bps(0, 0), Some(0));
        assert_eq!(utilization_bps(620, 1_000), Some(6_200));
        assert_eq!(utilization_bps(1, 3), Some(3_333));
        assert_eq!(utilization_bps(2_000, 1_000), Some(10_000));
    }

    #[test]
    fn interest_one_year_at_kink() {
        // 1_000_000 borrowed, 12% APR, one year => 120_000
        let i = accrued_interest(1_000_000, 1_200, SECONDS_PER_YEAR as i64).unwrap();
        assert_eq!(i, 120_000);
        // half a year at 7%
        let i = accrued_interest(1_000_000, 700, (SECONDS_PER_YEAR / 2) as i64).unwrap();
        assert_eq!(i, 35_000);
        assert_eq!(accrued_interest(1_000_000, 700, 0), Some(0));
        assert_eq!(accrued_interest(1_000_000, 700, -5), Some(0));
    }

    #[test]
    fn interest_split_with_fee() {
        assert_eq!(split_interest(120_000, 1_500), Some((102_000, 18_000)));
        assert_eq!(split_interest(1, 1_500), Some((1, 0)));
        assert_eq!(split_interest(120_000, 0), Some((120_000, 0)));
    }

    #[test]
    fn supply_rate() {
        // borrow 12%, util 80%, fee 10% => 12% * 0.8 * 0.9 = 8.64%
        assert_eq!(supply_rate_bps(1_200, 8_000, 1_000), Some(864));
    }

    #[test]
    fn borrow_index_growth() {
        let idx = next_borrow_index(INDEX_SCALE, 1_000_000, 120_000).unwrap();
        assert_eq!(idx, INDEX_SCALE * 112 / 100);
        assert_eq!(next_borrow_index(INDEX_SCALE, 0, 0), Some(INDEX_SCALE));
        let shares = borrow_shares_for_amount(1_000_000, INDEX_SCALE).unwrap();
        assert_eq!(debt_from_shares(shares, idx), Some(1_120_000));
    }

    #[test]
    fn borrow_share_rounding_favours_protocol() {
        let idx = INDEX_SCALE * 3 / 2; // 1.5
                                       // 10 / 1.5 = 6.666.. -> 7 shares
        assert_eq!(borrow_shares_for_amount(10, idx), Some(7));
        // repay 10 -> 6 shares
        assert_eq!(repay_shares_for_amount(10, idx), Some(6));
        // debt of 7 shares = 10.5 -> 11
        assert_eq!(debt_from_shares(7, idx), Some(11));
    }

    #[test]
    fn supply_share_accounting() {
        // first deposit is 1:1
        assert_eq!(supply_shares_for_deposit(1_000, 0, 0), Some(1_000));
        // pool grew 10% from interest: 1_000 shares backed by 1_100
        assert_eq!(supply_shares_for_deposit(1_100, 1_000, 1_100), Some(1_000));
        assert_eq!(assets_for_supply_shares(1_000, 2_000, 2_200), Some(1_100));
        assert_eq!(supply_shares_for_withdraw(1_100, 2_000, 2_200), Some(1_000));
        // rounds up
        assert_eq!(supply_shares_for_withdraw(1, 3, 2), Some(2));
    }

    #[test]
    fn collateral_valuation_wbtc_quote() {
        // 1.763e-7 WBTC per token; WBTC has 8 decimals => 17.63 WBTC base units per token
        // price_e8 = 17.63 * 1e8 = 1_763_000_000
        let price = 1_763_000_000u128;
        // 1_000 tokens (6 decimals) = 1_000_000_000 base units -> 17_630 WBTC base units
        assert_eq!(collateral_value(1_000_000_000, price, 6), Some(17_630));
        // 5.042e-9 WBTC per token => 0.5042 base units per token; price_e8 = 50_420_000
        assert_eq!(collateral_value(1_000_000_000, 50_420_000, 6), Some(504));
    }

    #[test]
    fn ltv_and_health_factor() {
        // collateral worth 10_000, debt 4_000 => LTV 40%
        assert_eq!(ltv_bps(4_000, 10_000), Some(4_000));
        // threshold 50% => HF = 10_000 * 0.5 / 4_000 = 1.25
        assert_eq!(health_factor_e4(10_000, 5_000, 4_000), Some(12_500));
        assert_eq!(is_healthy(10_000, 5_000, 4_000), Some(true));
        // debt 5_000 => HF exactly 1.0, still healthy
        assert_eq!(health_factor_e4(10_000, 5_000, 5_000), Some(10_000));
        assert_eq!(is_healthy(10_000, 5_000, 5_000), Some(true));
        // debt 5_001 => liquidatable
        assert_eq!(is_healthy(10_000, 5_000, 5_001), Some(false));
        // no debt
        assert_eq!(health_factor_e4(0, 5_000, 0), Some(u128::MAX));
        assert_eq!(is_healthy(0, 5_000, 0), Some(true));
        assert_eq!(ltv_bps(0, 0), Some(0));
        assert_eq!(ltv_bps(1, 0), None);
    }

    #[test]
    fn max_borrow() {
        // 10_000 collateral value, max LTV 40%, debt 1_000 => 3_000 remaining
        assert_eq!(max_borrow_remaining(10_000, 4_000, 1_000), Some(3_000));
        assert_eq!(max_borrow_remaining(10_000, 4_000, 5_000), Some(0));
        assert_eq!(within_max_ltv(10_000, 4_000, 4_000), Some(true));
        assert_eq!(within_max_ltv(10_000, 4_000, 4_001), Some(false));
    }

    #[test]
    fn liquidation_price() {
        // 1_000 tokens (6 dec), debt 8_815 borrow base units, threshold 50%
        let p = liquidation_price_e8(8_815, 1_000_000_000, 6, 5_000).unwrap();
        assert_eq!(p, 1_763_000_000);
        assert_eq!(liquidation_price_e8(0, 1_000, 6, 5_000), Some(0));
    }

    #[test]
    fn liquidation_bonus_math() {
        let price = 1_763_000_000u128;
        // repay 1_000; collateral equivalent = 1000 * 1e14 / 1.763e9 = 56_721_497
        // with 8% bonus => 61_259_217
        let q = liquidation_quote(1_000, 5_000, 1_000_000_000, price, 6, 800).unwrap();
        assert_eq!(q.repay_amount, 1_000);
        assert_eq!(q.seize_amount, 61_259_216);

        // repay capped at position debt
        let q = liquidation_quote(9_999, 1_000, 1_000_000_000, price, 6, 800).unwrap();
        assert_eq!(q.repay_amount, 1_000);
    }

    #[test]
    fn liquidation_caps_at_available_collateral() {
        let price = 1_763_000_000u128;
        // position has only 10_000_000 collateral base units (~176 borrow base units)
        let q = liquidation_quote(1_000, 1_000, 10_000_000, price, 6, 800).unwrap();
        assert_eq!(q.seize_amount, 10_000_000);
        // worth 176 base units; repay = 176 / 1.08 = 162
        assert_eq!(q.repay_amount, 162);
    }

    #[test]
    fn liquidation_zero_bonus() {
        let price = 100_000_000u128 * 1_000_000; // 1 token = 1_000_000 borrow base units
        let q = liquidation_quote(500, 1_000, 1_000_000_000, price, 6, 0).unwrap();
        assert_eq!(q.seize_amount, 500);
        assert_eq!(liquidation_quote(500, 1_000, 1_000, 0, 6, 0), None);
    }

    #[test]
    fn param_validation_boundaries() {
        let ok = |a, b, c, d, e, f, g, h| validate_vault_params(a, b, c, d, e, f, g, h);
        assert_eq!(ok(4_000, 5_000, 800, 1, BASE, KINK, S1, S2), Ok(()));
        // max_ltv == threshold
        assert_eq!(
            ok(5_000, 5_000, 800, 1, BASE, KINK, S1, S2),
            Err(ParamError::Risk)
        );
        // max_ltv > threshold
        assert_eq!(
            ok(5_500, 5_000, 800, 1, BASE, KINK, S1, S2),
            Err(ParamError::Risk)
        );
        // threshold == 100%
        assert_eq!(
            ok(5_000, 10_000, 0, 1, BASE, KINK, S1, S2),
            Err(ParamError::Risk)
        );
        // zero max_ltv
        assert_eq!(
            ok(0, 5_000, 0, 1, BASE, KINK, S1, S2),
            Err(ParamError::Risk)
        );
        // bonus too large
        assert_eq!(
            ok(4_000, 5_000, 2_501, 1, BASE, KINK, S1, S2),
            Err(ParamError::Bonus)
        );
        // threshold 95% with 10% bonus: 1.045 > 1
        assert_eq!(
            ok(4_000, 9_500, 1_000, 1, BASE, KINK, S1, S2),
            Err(ParamError::BonusExceedsThreshold)
        );
        // threshold 90% with 10% bonus: 0.99 <= 1
        assert_eq!(ok(4_000, 9_000, 1_000, 1, BASE, KINK, S1, S2), Ok(()));
        // zero cap
        assert_eq!(
            ok(4_000, 5_000, 800, 0, BASE, KINK, S1, S2),
            Err(ParamError::BorrowCap)
        );
        // kink bounds
        assert_eq!(
            ok(4_000, 5_000, 800, 1, BASE, 0, S1, S2),
            Err(ParamError::RateModel)
        );
        assert_eq!(
            ok(4_000, 5_000, 800, 1, BASE, 10_000, S1, S2),
            Err(ParamError::RateModel)
        );
        // rate cap
        assert_eq!(
            ok(4_000, 5_000, 800, 1, 60_000, KINK, 30_000, 20_000),
            Err(ParamError::RateModel)
        );
    }

    #[test]
    fn mul_div_overflow_and_zero() {
        assert_eq!(mul_div(u128::MAX, 2, 1, Round::Down), None);
        assert_eq!(mul_div(1, 1, 0, Round::Down), None);
        assert_eq!(mul_div(10, 1, 3, Round::Up), Some(4));
        assert_eq!(mul_div(10, 1, 3, Round::Down), Some(3));
        assert_eq!(mul_div(9, 1, 3, Round::Up), Some(3));
    }
}
