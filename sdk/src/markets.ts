import { PublicKey } from "@solana/web3.js";
import { RateModel } from "./math";

/** Wrapped BTC (Portal) mint on Solana mainnet, 8 decimals. */
export const WBTC_MINT = new PublicKey("3NZ9JMVBmGAqocybic2c7LQCJScmgsAZ6vQqTDzcqmJh");
/** USDC mint on Solana mainnet, 6 decimals. */
export const USDC_MINT = new PublicKey("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v");

export type BorrowAsset = "WBTC" | "USDC";

export const BORROW_ASSETS: Record<BorrowAsset, { mint: PublicKey; decimals: number }> = {
  WBTC: { mint: WBTC_MINT, decimals: 8 },
  USDC: { mint: USDC_MINT, decimals: 6 },
};

/** Default kinked rate model shared by the Letchy markets. */
export const DEFAULT_RATE_MODEL: Required<RateModel> = {
  baseRateBps: 200,
  kinkUtilBps: 8_000,
  slope1Bps: 1_000,
  slope2Bps: 6_000,
};

export interface RuneMarketConfig {
  ticker: string;
  name: string;
  collateralMint: PublicKey;
  collateralDecimals: number;
  /** Token program that owns the collateral mint. */
  collateralTokenProgram: "spl-token" | "token-2022";
  maxLtvBps: number;
  liqThresholdBps: number;
  liqBonusBps: number;
  rateModel: Required<RateModel>;
}

/** Graduated Etchy Rune markets. */
export const RUNE_MARKETS: RuneMarketConfig[] = [
  {
    ticker: "ETCHY",
    name: "Etchy",
    collateralMint: new PublicKey("GM8EysYT8NRSsoULdeYShbRsUdhoUoiB9EN4eW3YETCH"),
    collateralDecimals: 6,
    collateralTokenProgram: "spl-token",
    maxLtvBps: 4_000,
    liqThresholdBps: 5_000,
    liqBonusBps: 800,
    rateModel: DEFAULT_RATE_MODEL,
  },
  {
    ticker: "LAURA",
    name: "Laura Sats",
    collateralMint: new PublicKey("CEiGQGYpAtgP6X6RSusNg17UBEAYgWBnzsNegLyTETCH"),
    collateralDecimals: 6,
    collateralTokenProgram: "token-2022",
    maxLtvBps: 3_500,
    liqThresholdBps: 4_500,
    liqBonusBps: 1_000,
    rateModel: DEFAULT_RATE_MODEL,
  },
  {
    ticker: "OPCAT",
    name: "OP_CAT",
    collateralMint: new PublicKey("BJL6UgRceGFc5JVtX7EPrVQdCbertqNtyVdAFWyHETCH"),
    collateralDecimals: 6,
    collateralTokenProgram: "token-2022",
    maxLtvBps: 3_000,
    liqThresholdBps: 4_000,
    liqBonusBps: 1_000,
    rateModel: DEFAULT_RATE_MODEL,
  },
  {
    ticker: "BCAT",
    name: "Mine Cat",
    collateralMint: new PublicKey("AVgi5hmrcp5Qb1VS5tWgqc3i7v51DySWPqRSa1cQETCH"),
    collateralDecimals: 6,
    collateralTokenProgram: "spl-token",
    maxLtvBps: 2_500,
    liqThresholdBps: 3_500,
    liqBonusBps: 1_200,
    rateModel: DEFAULT_RATE_MODEL,
  },
  {
    ticker: "INSCRIBOOR",
    name: "INSCRIBOOR",
    collateralMint: new PublicKey("3WYmcE3JC61otswaiD1nJw9zg8etxtrYWHRqsxm8ETCH"),
    collateralDecimals: 6,
    collateralTokenProgram: "spl-token",
    maxLtvBps: 2_500,
    liqThresholdBps: 3_500,
    liqBonusBps: 1_200,
    rateModel: DEFAULT_RATE_MODEL,
  },
];

export function getMarket(ticker: string): RuneMarketConfig {
  const m = RUNE_MARKETS.find((x) => x.ticker.toUpperCase() === ticker.replace(/^\$/, "").toUpperCase());
  if (!m) throw new Error(`unknown market: ${ticker}`);
  return m;
}
