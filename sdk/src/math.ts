/**
 * Fixed-point math mirroring `programs/letchy-vault/src/math.rs`.
 *
 * All amounts are bigints in base units. Rates, LTVs and thresholds are in
 * basis points (1 bp = 0.01%). Rounding directions match the on-chain program.
 */

export const BPS = 10_000n;
export const INDEX_SCALE = 1_000_000_000_000n;
export const PRICE_SCALE = 100_000_000n;
export const SECONDS_PER_YEAR = 31_536_000n;

export type Rounding = "down" | "up";

export function mulDiv(a: bigint, b: bigint, d: bigint, round: Rounding = "down"): bigint {
  if (d === 0n) throw new RangeError("division by zero");
  const prod = a * b;
  const q = prod / d;
  return round === "up" && prod % d !== 0n ? q + 1n : q;
}

/** Utilization in bps: borrowed / supplied, capped at 10_000. */
export function utilizationBps(totalBorrowed: bigint, totalSupplied: bigint): bigint {
  if (totalSupplied === 0n) return 0n;
  const u = mulDiv(totalBorrowed, BPS, totalSupplied);
  return u > BPS ? BPS : u;
}

export interface RateModel {
  baseRateBps: number | bigint;
  kinkUtilBps: number | bigint;
  slope1Bps: number | bigint;
  slope2Bps: number | bigint;
}

/**
 * Kinked annual borrow rate (bps):
 *   U <= kink: base + slope1 * U / kink
 *   U >  kink: base + slope1 + slope2 * (U - kink) / (1 - kink)
 */
export function borrowRateBps(utilBps: bigint, m: RateModel): bigint {
  const kink = BigInt(m.kinkUtilBps);
  if (kink === 0n || kink >= BPS) throw new RangeError("invalid kink");
  const u = utilBps > BPS ? BPS : utilBps;
  const base = BigInt(m.baseRateBps);
  if (u <= kink) return base + mulDiv(BigInt(m.slope1Bps), u, kink);
  return base + BigInt(m.slope1Bps) + mulDiv(BigInt(m.slope2Bps), u - kink, BPS - kink);
}

/** Supply rate (bps) = borrowRate * utilization * (1 - fee). */
export function supplyRateBps(borrowRate: bigint, utilBps: bigint, feeBps: number | bigint): bigint {
  const u = utilBps > BPS ? BPS : utilBps;
  const gross = mulDiv(borrowRate, u, BPS);
  return mulDiv(gross, BPS - BigInt(feeBps), BPS);
}

/** Interest accrued over elapsedSecs, rounded down. */
export function accruedInterest(totalBorrowed: bigint, rateBps: bigint, elapsedSecs: bigint): bigint {
  if (elapsedSecs <= 0n || totalBorrowed === 0n || rateBps === 0n) return 0n;
  return mulDiv(totalBorrowed, rateBps * elapsedSecs, BPS * SECONDS_PER_YEAR);
}

/** Split interest into [supplier share, protocol fee share]. */
export function splitInterest(interest: bigint, feeBps: number | bigint): [bigint, bigint] {
  const fee = mulDiv(interest, BigInt(feeBps), BPS);
  return [interest - fee, fee];
}

export function nextBorrowIndex(index: bigint, totalBorrowed: bigint, interest: bigint): bigint {
  if (totalBorrowed === 0n || interest === 0n) return index;
  return mulDiv(index, totalBorrowed + interest, totalBorrowed);
}

/** Debt owed by borrow shares, rounded up. */
export function debtFromShares(shares: bigint, index: bigint): bigint {
  return mulDiv(shares, index, INDEX_SCALE, "up");
}

export function borrowSharesForAmount(amount: bigint, index: bigint): bigint {
  return mulDiv(amount, INDEX_SCALE, index, "up");
}

export function repaySharesForAmount(amount: bigint, index: bigint): bigint {
  return mulDiv(amount, INDEX_SCALE, index);
}

export function supplySharesForDeposit(
  amount: bigint,
  totalSupplyShares: bigint,
  totalSupplied: bigint,
): bigint {
  if (totalSupplyShares === 0n || totalSupplied === 0n) return amount;
  return mulDiv(amount, totalSupplyShares, totalSupplied);
}

export function assetsForSupplyShares(
  shares: bigint,
  totalSupplyShares: bigint,
  totalSupplied: bigint,
): bigint {
  if (totalSupplyShares === 0n) return 0n;
  return mulDiv(shares, totalSupplied, totalSupplyShares);
}

export function supplySharesForWithdraw(
  amount: bigint,
  totalSupplyShares: bigint,
  totalSupplied: bigint,
): bigint {
  if (totalSupplied === 0n) throw new RangeError("empty supply");
  return mulDiv(amount, totalSupplyShares, totalSupplied, "up");
}

export function pow10(decimals: number): bigint {
  return 10n ** BigInt(decimals);
}

/**
 * Value of `collateralAmount` (collateral base units) in borrow-asset base units.
 * `priceE8` = price of one whole collateral token in borrow-asset base units * 1e8.
 */
export function collateralValue(
  collateralAmount: bigint,
  priceE8: bigint,
  collateralDecimals: number,
): bigint {
  return mulDiv(collateralAmount, priceE8, pow10(collateralDecimals) * PRICE_SCALE);
}

/** Convert a price quoted in whole borrow tokens per whole collateral token to priceE8. */
export function priceToE8(priceInBorrowTokens: number | string, borrowDecimals: number): bigint {
  const [intPart, fracPart = ""] = String(priceInBorrowTokens).split(".");
  const digits = intPart + fracPart;
  const scale = borrowDecimals + 8 - fracPart.length;
  const raw = BigInt(digits);
  if (scale >= 0) return raw * 10n ** BigInt(scale);
  return raw / 10n ** BigInt(-scale);
}

/** Loan-to-value in bps, rounded up. Returns null when there is debt but no collateral value. */
export function ltvBps(debt: bigint, collateralVal: bigint): bigint | null {
  if (debt === 0n) return 0n;
  if (collateralVal === 0n) return null;
  return mulDiv(debt, BPS, collateralVal, "up");
}

/** Health factor scaled by 1e4 (10_000 = 1.0). Null when there is no debt (infinite). */
export function healthFactorE4(collateralVal: bigint, liqThresholdBps: number | bigint, debt: bigint): bigint | null {
  if (debt === 0n) return null;
  return mulDiv(collateralVal, BigInt(liqThresholdBps), debt);
}

export function isHealthy(collateralVal: bigint, liqThresholdBps: number | bigint, debt: bigint): boolean {
  return collateralVal * BigInt(liqThresholdBps) >= debt * BPS;
}

export function withinMaxLtv(collateralVal: bigint, maxLtvBps: number | bigint, debt: bigint): boolean {
  return isHealthy(collateralVal, maxLtvBps, debt);
}

export function maxBorrowRemaining(collateralVal: bigint, maxLtvBps: number | bigint, debt: bigint): bigint {
  const maxDebt = mulDiv(collateralVal, BigInt(maxLtvBps), BPS);
  return maxDebt > debt ? maxDebt - debt : 0n;
}

/** Collateral price (priceE8 units) at which health factor reaches 1.0. */
export function liquidationPriceE8(
  debt: bigint,
  collateralAmount: bigint,
  collateralDecimals: number,
  liqThresholdBps: number | bigint,
): bigint {
  if (debt === 0n) return 0n;
  if (collateralAmount === 0n || BigInt(liqThresholdBps) === 0n) throw new RangeError("invalid position");
  const numScale = BPS * pow10(collateralDecimals) * PRICE_SCALE;
  return mulDiv(debt, numScale, collateralAmount * BigInt(liqThresholdBps), "up");
}

export interface LiquidationQuote {
  repayAmount: bigint;
  seizeAmount: bigint;
}

/**
 * Collateral seized for repaying `repayAmount`, including the liquidation bonus.
 * If the seize exceeds the position's collateral, all collateral is seized and the
 * repayment is reduced proportionally.
 */
export function liquidationQuote(
  repayAmount: bigint,
  positionDebt: bigint,
  positionCollateral: bigint,
  priceE8: bigint,
  collateralDecimals: number,
  liqBonusBps: number | bigint,
): LiquidationQuote {
  if (priceE8 === 0n) throw new RangeError("price is zero");
  const repay = repayAmount < positionDebt ? repayAmount : positionDebt;
  const unit = pow10(collateralDecimals) * PRICE_SCALE;
  const bonusFactor = BPS + BigInt(liqBonusBps);
  const base = mulDiv(repay, unit, priceE8);
  const seize = mulDiv(base, bonusFactor, BPS);
  if (seize <= positionCollateral) return { repayAmount: repay, seizeAmount: seize };
  const collateralVal = mulDiv(positionCollateral, priceE8, unit);
  let adjusted = mulDiv(collateralVal, BPS, bonusFactor);
  if (adjusted > positionDebt) adjusted = positionDebt;
  return { repayAmount: adjusted, seizeAmount: positionCollateral };
}
