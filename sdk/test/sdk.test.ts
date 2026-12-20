import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { Keypair, PublicKey } from "@solana/web3.js";
import * as sdk from "../src";

const RATE = { baseRateBps: 200, kinkUtilBps: 8_000, slope1Bps: 1_000, slope2Bps: 6_000 };

test("kinked borrow rate matches program test vectors", () => {
  assert.equal(sdk.borrowRateBps(0n, RATE), 200n);
  assert.equal(sdk.borrowRateBps(4_000n, RATE), 700n);
  assert.equal(sdk.borrowRateBps(8_000n, RATE), 1_200n);
  assert.equal(sdk.borrowRateBps(9_000n, RATE), 4_200n);
  assert.equal(sdk.borrowRateBps(10_000n, RATE), 7_200n);
  assert.equal(sdk.borrowRateBps(12_000n, RATE), 7_200n);
  let prev = 0n;
  for (let u = 0n; u <= 10_000n; u++) {
    const r = sdk.borrowRateBps(u, RATE);
    assert.ok(r >= prev);
    prev = r;
  }
});

test("utilization, interest and fee split", () => {
  assert.equal(sdk.utilizationBps(0n, 0n), 0n);
  assert.equal(sdk.utilizationBps(620n, 1_000n), 6_200n);
  assert.equal(sdk.utilizationBps(1n, 3n), 3_333n);
  assert.equal(sdk.accruedInterest(1_000_000n, 1_200n, sdk.SECONDS_PER_YEAR), 120_000n);
  assert.equal(sdk.accruedInterest(1_000_000n, 700n, sdk.SECONDS_PER_YEAR / 2n), 35_000n);
  assert.deepEqual(sdk.splitInterest(120_000n, 1_500), [102_000n, 18_000n]);
  assert.equal(sdk.supplyRateBps(1_200n, 8_000n, 1_000), 864n);
  assert.equal(sdk.nextBorrowIndex(sdk.INDEX_SCALE, 1_000_000n, 120_000n), (sdk.INDEX_SCALE * 112n) / 100n);
});

test("share rounding favours the protocol", () => {
  const idx = (sdk.INDEX_SCALE * 3n) / 2n;
  assert.equal(sdk.borrowSharesForAmount(10n, idx), 7n);
  assert.equal(sdk.repaySharesForAmount(10n, idx), 6n);
  assert.equal(sdk.debtFromShares(7n, idx), 11n);
  assert.equal(sdk.supplySharesForDeposit(1_000n, 0n, 0n), 1_000n);
  assert.equal(sdk.supplySharesForWithdraw(1n, 3n, 2n), 2n);
});

test("collateral value, LTV, health factor", () => {
  assert.equal(sdk.collateralValue(1_000_000_000n, 1_763_000_000n, 6), 17_630n);
  assert.equal(sdk.collateralValue(1_000_000_000n, 50_420_000n, 6), 504n);
  assert.equal(sdk.ltvBps(4_000n, 10_000n), 4_000n);
  assert.equal(sdk.healthFactorE4(10_000n, 5_000, 4_000n), 12_500n);
  assert.equal(sdk.isHealthy(10_000n, 5_000, 5_000n), true);
  assert.equal(sdk.isHealthy(10_000n, 5_000, 5_001n), false);
  assert.equal(sdk.maxBorrowRemaining(10_000n, 4_000, 1_000n), 3_000n);
  assert.equal(sdk.liquidationPriceE8(8_815n, 1_000_000_000n, 6, 5_000), 1_763_000_000n);
});

test("liquidation quotes", () => {
  const q = sdk.liquidationQuote(1_000n, 5_000n, 1_000_000_000n, 1_763_000_000n, 6, 800);
  assert.deepEqual(q, { repayAmount: 1_000n, seizeAmount: 61_259_216n });
  const capped = sdk.liquidationQuote(1_000n, 1_000n, 10_000_000n, 1_763_000_000n, 6, 800);
  assert.deepEqual(capped, { repayAmount: 162n, seizeAmount: 10_000_000n });
});

test("price conversion to e8", () => {
  // 1.763e-7 WBTC per token, WBTC 8 decimals -> 17.63 base units -> 1_763_000_000
  assert.equal(sdk.priceToE8("0.0000001763", 8), 1_763_000_000n);
  assert.equal(sdk.priceToE8(0.008186, 6), 818_600_000_000n);
});

test("PDA derivations are deterministic and distinct per market", () => {
  const a = sdk.deriveMarketAddresses(sdk.RUNE_MARKETS[0].collateralMint, sdk.WBTC_MINT);
  const b = sdk.deriveMarketAddresses(sdk.RUNE_MARKETS[0].collateralMint, sdk.WBTC_MINT);
  assert.ok(a.vault.address.equals(b.vault.address));
  const c = sdk.deriveMarketAddresses(sdk.RUNE_MARKETS[0].collateralMint, sdk.USDC_MINT);
  assert.ok(!a.vault.address.equals(c.vault.address));
  const d = sdk.deriveMarketAddresses(sdk.RUNE_MARKETS[1].collateralMint, sdk.WBTC_MINT);
  assert.ok(!a.vault.address.equals(d.vault.address));
  const [expected] = PublicKey.findProgramAddressSync(
    [Buffer.from("vault"), sdk.RUNE_MARKETS[0].collateralMint.toBuffer(), sdk.WBTC_MINT.toBuffer()],
    sdk.LETCHY_PROGRAM_ID,
  );
  assert.ok(a.vault.address.equals(expected));
  const owner = Keypair.generate().publicKey;
  const pos = sdk.findPositionPda(a.vault.address, owner);
  assert.ok(PublicKey.isOnCurve(pos.address) === false);
});

test("five graduated rune markets with valid risk parameters", () => {
  assert.deepEqual(
    sdk.RUNE_MARKETS.map((m) => m.ticker),
    ["ETCHY", "LAURA", "OPCAT", "BCAT", "INSCRIBOOR"],
  );
  for (const m of sdk.RUNE_MARKETS) {
    assert.ok(m.maxLtvBps > 0 && m.maxLtvBps < m.liqThresholdBps && m.liqThresholdBps < 10_000, m.ticker);
    assert.ok(m.liqThresholdBps * (10_000 + m.liqBonusBps) <= 100_000_000, m.ticker);
  }
  assert.equal(sdk.getMarket("$laura").ticker, "LAURA");
});

test("instruction discriminators and account lists match the program IDL", () => {
  const idl = JSON.parse(readFileSync(join(__dirname, "..", "idl", "letchy_vault.json"), "utf8"));
  assert.equal(idl.address, sdk.LETCHY_PROGRAM_ID.toBase58());
  for (const ixDef of idl.instructions) {
    const d = (sdk.DISCRIMINATORS as Record<string, readonly number[]>)[ixDef.name];
    if (!d) continue;
    const expected = createHash("sha256").update(`global:${ixDef.name}`).digest().subarray(0, 8);
    assert.deepEqual(Buffer.from(d), expected, ixDef.name);
    assert.deepEqual(ixDef.discriminator, Array.from(d), ixDef.name);
  }

  const owner = Keypair.generate().publicKey;
  const m = { collateralMint: sdk.RUNE_MARKETS[0].collateralMint, borrowMint: sdk.WBTC_MINT };
  const cases: [string, ReturnType<typeof sdk.borrowIx>][] = [
    ["borrow", sdk.borrowIx({ ...m, owner, ownerBorrowAccount: owner, amount: 5n })],
    ["deposit_collateral", sdk.depositCollateralIx({ ...m, owner, ownerCollateralAccount: owner, amount: 5n })],
    ["withdraw_collateral", sdk.withdrawCollateralIx({ ...m, owner, ownerCollateralAccount: owner, amount: 5n })],
    ["supply_liquidity", sdk.supplyLiquidityIx({ ...m, supplier: owner, supplierBorrowAccount: owner, amount: 5n })],
    ["withdraw_liquidity", sdk.withdrawLiquidityIx({ ...m, supplier: owner, supplierBorrowAccount: owner, amount: 5n })],
    ["repay", sdk.repayIx({ ...m, payer: owner, positionOwner: owner, payerBorrowAccount: owner, amount: sdk.ALL })],
    [
      "liquidate",
      sdk.liquidateIx({
        ...m,
        liquidator: owner,
        positionOwner: owner,
        liquidatorBorrowAccount: owner,
        liquidatorCollateralAccount: owner,
        repayAmount: 5n,
      }),
    ],
    ["accrue_interest", sdk.accrueInterestIx(m)],
    ["update_oracle_price", sdk.updateOraclePriceIx({ ...m, oracleAuthority: owner, priceE8: 1n, timestamp: 1n })],
  ];
  for (const [name, built] of cases) {
    const def = idl.instructions.find((i: { name: string }) => i.name === name);
    assert.equal(built.keys.length, def.accounts.length, name);
    def.accounts.forEach((acc: { signer?: boolean; writable?: boolean }, i: number) => {
      assert.equal(built.keys[i].isSigner, !!acc.signer, `${name}[${i}] signer`);
      assert.equal(built.keys[i].isWritable, !!acc.writable, `${name}[${i}] writable`);
    });
    assert.ok(built.programId.equals(sdk.LETCHY_PROGRAM_ID));
  }
  const borrow = sdk.borrowIx({ ...m, owner, ownerBorrowAccount: owner, amount: 0x0102030405060708n });
  assert.equal(borrow.data.length, 16);
  assert.equal(borrow.data.readBigUInt64LE(8), 0x0102030405060708n);
});

test("account decoders", () => {
  const vault = Keypair.generate().publicKey;
  const owner = Keypair.generate().publicKey;
  const buf = Buffer.alloc(8 + 32 + 32 + 8 + 16 + 16 + 1);
  let o = 8;
  vault.toBuffer().copy(buf, o); o += 32;
  owner.toBuffer().copy(buf, o); o += 32;
  buf.writeBigUInt64LE(123n, o); o += 8;
  buf.writeBigUInt64LE(7n, o); buf.writeBigUInt64LE(1n, o + 8); o += 16;
  buf.writeBigUInt64LE(9n, o); o += 16;
  buf.writeUInt8(254, o);
  const p = sdk.decodeUserPosition(buf);
  assert.ok(p.vault.equals(vault));
  assert.ok(p.owner.equals(owner));
  assert.equal(p.collateralAmount, 123n);
  assert.equal(p.borrowShares, 7n + (1n << 64n));
  assert.equal(p.supplyShares, 9n);
  assert.equal(p.bump, 254);
});
