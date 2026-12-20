import {
  AccountMeta,
  PublicKey,
  SystemProgram,
  TransactionInstruction,
} from "@solana/web3.js";
import { LETCHY_PROGRAM_ID, TOKEN_PROGRAM_ID, deriveMarketAddresses, findPositionPda } from "./pda";

/** Anchor instruction discriminators (sha256("global:<name>")[..8]). */
export const DISCRIMINATORS = {
  initialize_protocol: [188, 233, 252, 106, 134, 146, 202, 91],
  set_paused: [91, 60, 125, 192, 176, 225, 166, 218],
  set_fee_bps: [2, 161, 245, 141, 111, 32, 39, 198],
  create_rune_vault: [238, 221, 49, 100, 51, 121, 167, 27],
  update_vault_params: [70, 157, 73, 56, 190, 227, 31, 133],
  collect_reserves: [3, 250, 25, 134, 244, 191, 22, 34],
  set_oracle_authority: [39, 155, 66, 106, 213, 226, 114, 174],
  update_oracle_price: [14, 35, 163, 150, 65, 116, 149, 154],
  accrue_interest: [47, 40, 115, 198, 91, 12, 222, 49],
  supply_liquidity: [24, 97, 59, 127, 241, 107, 44, 144],
  withdraw_liquidity: [149, 158, 33, 185, 47, 243, 253, 31],
  deposit_collateral: [156, 131, 142, 116, 146, 247, 162, 120],
  withdraw_collateral: [115, 135, 168, 106, 139, 214, 138, 150],
  borrow: [228, 253, 131, 202, 207, 116, 89, 18],
  repay: [234, 103, 67, 82, 208, 234, 219, 166],
  liquidate: [223, 179, 226, 125, 48, 46, 39, 74],
} as const;

/** Pass as amount to withdraw all supplied liquidity or repay all debt. */
export const ALL = (1n << 64n) - 1n;

export interface VaultParamsInput {
  maxLtvBps: number;
  liqThresholdBps: number;
  liqBonusBps: number;
  borrowCap: bigint;
  baseRateBps: number;
  kinkUtilBps: number;
  slope1Bps: number;
  slope2Bps: number;
}

class Writer {
  private parts: Buffer[] = [];
  bytes(b: ArrayLike<number> | Buffer) {
    this.parts.push(Buffer.from(b as Uint8Array));
    return this;
  }
  u8(v: number) {
    const b = Buffer.alloc(1);
    b.writeUInt8(v);
    return this.bytes(b);
  }
  bool(v: boolean) {
    return this.u8(v ? 1 : 0);
  }
  u16(v: number) {
    const b = Buffer.alloc(2);
    b.writeUInt16LE(v);
    return this.bytes(b);
  }
  u64(v: bigint) {
    const b = Buffer.alloc(8);
    b.writeBigUInt64LE(v);
    return this.bytes(b);
  }
  i64(v: bigint) {
    const b = Buffer.alloc(8);
    b.writeBigInt64LE(v);
    return this.bytes(b);
  }
  u128(v: bigint) {
    const b = Buffer.alloc(16);
    b.writeBigUInt64LE(v & ((1n << 64n) - 1n), 0);
    b.writeBigUInt64LE(v >> 64n, 8);
    return this.bytes(b);
  }
  pubkey(k: PublicKey) {
    return this.bytes(k.toBuffer());
  }
  params(p: VaultParamsInput) {
    return this.u16(p.maxLtvBps)
      .u16(p.liqThresholdBps)
      .u16(p.liqBonusBps)
      .u64(p.borrowCap)
      .u16(p.baseRateBps)
      .u16(p.kinkUtilBps)
      .u16(p.slope1Bps)
      .u16(p.slope2Bps);
  }
  build(): Buffer {
    return Buffer.concat(this.parts);
  }
}

const ro = (pubkey: PublicKey): AccountMeta => ({ pubkey, isSigner: false, isWritable: false });
const rw = (pubkey: PublicKey): AccountMeta => ({ pubkey, isSigner: false, isWritable: true });
const signer = (pubkey: PublicKey, writable = false): AccountMeta => ({
  pubkey,
  isSigner: true,
  isWritable: writable,
});

function ix(programId: PublicKey, keys: AccountMeta[], data: Buffer): TransactionInstruction {
  return new TransactionInstruction({ programId, keys, data });
}

export interface MarketKeys {
  collateralMint: PublicKey;
  borrowMint: PublicKey;
  collateralTokenProgram?: PublicKey;
  borrowTokenProgram?: PublicKey;
  programId?: PublicKey;
}

function market(k: MarketKeys) {
  const programId = k.programId ?? LETCHY_PROGRAM_ID;
  const a = deriveMarketAddresses(k.collateralMint, k.borrowMint, programId);
  return {
    programId,
    config: a.config.address,
    vault: a.vault.address,
    collateralVault: a.collateralVault.address,
    liquidityVault: a.liquidityVault.address,
    collateralTokenProgram: k.collateralTokenProgram ?? TOKEN_PROGRAM_ID,
    borrowTokenProgram: k.borrowTokenProgram ?? TOKEN_PROGRAM_ID,
  };
}

export function initializeProtocolIx(args: {
  admin: PublicKey;
  feeBps: number;
  oracleMaxAgeSecs: bigint;
  allowedBorrowMints: [PublicKey, PublicKey];
  programId?: PublicKey;
}): TransactionInstruction {
  const programId = args.programId ?? LETCHY_PROGRAM_ID;
  const config = deriveMarketAddresses(PublicKey.default, PublicKey.default, programId).config.address;
  const data = new Writer()
    .bytes(DISCRIMINATORS.initialize_protocol)
    .u16(args.feeBps)
    .i64(args.oracleMaxAgeSecs)
    .pubkey(args.allowedBorrowMints[0])
    .pubkey(args.allowedBorrowMints[1])
    .build();
  return ix(programId, [signer(args.admin, true), rw(config), ro(SystemProgram.programId)], data);
}

export function setPausedIx(admin: PublicKey, paused: boolean, programId = LETCHY_PROGRAM_ID) {
  const config = deriveMarketAddresses(PublicKey.default, PublicKey.default, programId).config.address;
  const data = new Writer().bytes(DISCRIMINATORS.set_paused).bool(paused).build();
  return ix(programId, [signer(admin), rw(config)], data);
}

export function createRuneVaultIx(
  args: MarketKeys & { admin: PublicKey; params: VaultParamsInput; oracleAuthority: PublicKey },
): TransactionInstruction {
  const m = market(args);
  const data = new Writer()
    .bytes(DISCRIMINATORS.create_rune_vault)
    .params(args.params)
    .pubkey(args.oracleAuthority)
    .build();
  return ix(
    m.programId,
    [
      signer(args.admin, true),
      rw(m.config),
      ro(args.collateralMint),
      ro(args.borrowMint),
      rw(m.vault),
      rw(m.collateralVault),
      rw(m.liquidityVault),
      ro(args.oracleAuthority),
      ro(m.collateralTokenProgram),
      ro(m.borrowTokenProgram),
      ro(SystemProgram.programId),
    ],
    data,
  );
}

export function updateVaultParamsIx(
  args: MarketKeys & { admin: PublicKey; params: VaultParamsInput },
): TransactionInstruction {
  const m = market(args);
  const data = new Writer().bytes(DISCRIMINATORS.update_vault_params).params(args.params).build();
  return ix(m.programId, [signer(args.admin), ro(m.config), rw(m.vault)], data);
}

export function updateOraclePriceIx(
  args: MarketKeys & { oracleAuthority: PublicKey; priceE8: bigint; timestamp: bigint },
): TransactionInstruction {
  const m = market(args);
  const data = new Writer()
    .bytes(DISCRIMINATORS.update_oracle_price)
    .u128(args.priceE8)
    .i64(args.timestamp)
    .build();
  return ix(m.programId, [signer(args.oracleAuthority), ro(m.config), rw(m.vault)], data);
}

export function accrueInterestIx(args: MarketKeys): TransactionInstruction {
  const m = market(args);
  const data = new Writer().bytes(DISCRIMINATORS.accrue_interest).build();
  return ix(m.programId, [ro(m.config), rw(m.vault)], data);
}

export function supplyLiquidityIx(
  args: MarketKeys & { supplier: PublicKey; supplierBorrowAccount: PublicKey; amount: bigint },
): TransactionInstruction {
  const m = market(args);
  const position = findPositionPda(m.vault, args.supplier, m.programId).address;
  const data = new Writer().bytes(DISCRIMINATORS.supply_liquidity).u64(args.amount).build();
  return ix(
    m.programId,
    [
      signer(args.supplier, true),
      ro(m.config),
      rw(m.vault),
      rw(position),
      ro(args.borrowMint),
      rw(m.liquidityVault),
      rw(args.supplierBorrowAccount),
      ro(m.borrowTokenProgram),
      ro(SystemProgram.programId),
    ],
    data,
  );
}

export function withdrawLiquidityIx(
  args: MarketKeys & { supplier: PublicKey; supplierBorrowAccount: PublicKey; amount: bigint },
): TransactionInstruction {
  const m = market(args);
  const position = findPositionPda(m.vault, args.supplier, m.programId).address;
  const data = new Writer().bytes(DISCRIMINATORS.withdraw_liquidity).u64(args.amount).build();
  return ix(
    m.programId,
    [
      signer(args.supplier),
      ro(m.config),
      rw(m.vault),
      rw(position),
      ro(args.borrowMint),
      rw(m.liquidityVault),
      rw(args.supplierBorrowAccount),
      ro(m.borrowTokenProgram),
    ],
    data,
  );
}

export function depositCollateralIx(
  args: MarketKeys & { owner: PublicKey; ownerCollateralAccount: PublicKey; amount: bigint },
): TransactionInstruction {
  const m = market(args);
  const position = findPositionPda(m.vault, args.owner, m.programId).address;
  const data = new Writer().bytes(DISCRIMINATORS.deposit_collateral).u64(args.amount).build();
  return ix(
    m.programId,
    [
      signer(args.owner, true),
      ro(m.config),
      rw(m.vault),
      rw(position),
      ro(args.collateralMint),
      rw(m.collateralVault),
      rw(args.ownerCollateralAccount),
      ro(m.collateralTokenProgram),
      ro(SystemProgram.programId),
    ],
    data,
  );
}

export function withdrawCollateralIx(
  args: MarketKeys & { owner: PublicKey; ownerCollateralAccount: PublicKey; amount: bigint },
): TransactionInstruction {
  const m = market(args);
  const position = findPositionPda(m.vault, args.owner, m.programId).address;
  const data = new Writer().bytes(DISCRIMINATORS.withdraw_collateral).u64(args.amount).build();
  return ix(
    m.programId,
    [
      signer(args.owner),
      ro(m.config),
      rw(m.vault),
      rw(position),
      ro(args.collateralMint),
      rw(m.collateralVault),
      rw(args.ownerCollateralAccount),
      ro(m.collateralTokenProgram),
    ],
    data,
  );
}

export function borrowIx(
  args: MarketKeys & { owner: PublicKey; ownerBorrowAccount: PublicKey; amount: bigint },
): TransactionInstruction {
  const m = market(args);
  const position = findPositionPda(m.vault, args.owner, m.programId).address;
  const data = new Writer().bytes(DISCRIMINATORS.borrow).u64(args.amount).build();
  return ix(
    m.programId,
    [
      signer(args.owner),
      ro(m.config),
      rw(m.vault),
      rw(position),
      ro(args.borrowMint),
      rw(m.liquidityVault),
      rw(args.ownerBorrowAccount),
      ro(m.borrowTokenProgram),
    ],
    data,
  );
}

export function repayIx(
  args: MarketKeys & {
    payer: PublicKey;
    positionOwner: PublicKey;
    payerBorrowAccount: PublicKey;
    amount: bigint;
  },
): TransactionInstruction {
  const m = market(args);
  const position = findPositionPda(m.vault, args.positionOwner, m.programId).address;
  const data = new Writer().bytes(DISCRIMINATORS.repay).u64(args.amount).build();
  return ix(
    m.programId,
    [
      signer(args.payer),
      ro(m.config),
      rw(m.vault),
      ro(args.positionOwner),
      rw(position),
      ro(args.borrowMint),
      rw(m.liquidityVault),
      rw(args.payerBorrowAccount),
      ro(m.borrowTokenProgram),
    ],
    data,
  );
}

export function liquidateIx(
  args: MarketKeys & {
    liquidator: PublicKey;
    positionOwner: PublicKey;
    liquidatorBorrowAccount: PublicKey;
    liquidatorCollateralAccount: PublicKey;
    repayAmount: bigint;
  },
): TransactionInstruction {
  const m = market(args);
  const position = findPositionPda(m.vault, args.positionOwner, m.programId).address;
  const data = new Writer().bytes(DISCRIMINATORS.liquidate).u64(args.repayAmount).build();
  return ix(
    m.programId,
    [
      signer(args.liquidator),
      ro(m.config),
      rw(m.vault),
      ro(args.positionOwner),
      rw(position),
      ro(args.borrowMint),
      ro(args.collateralMint),
      rw(m.liquidityVault),
      rw(m.collateralVault),
      rw(args.liquidatorBorrowAccount),
      rw(args.liquidatorCollateralAccount),
      ro(m.borrowTokenProgram),
      ro(m.collateralTokenProgram),
    ],
    data,
  );
}
