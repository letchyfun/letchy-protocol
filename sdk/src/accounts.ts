import { PublicKey } from "@solana/web3.js";

class Reader {
  private o = 8; // skip Anchor account discriminator
  constructor(private readonly buf: Buffer) {}
  pubkey(): PublicKey {
    const k = new PublicKey(this.buf.subarray(this.o, this.o + 32));
    this.o += 32;
    return k;
  }
  u8(): number {
    return this.buf[this.o++];
  }
  bool(): boolean {
    return this.u8() !== 0;
  }
  u16(): number {
    const v = this.buf.readUInt16LE(this.o);
    this.o += 2;
    return v;
  }
  u64(): bigint {
    const v = this.buf.readBigUInt64LE(this.o);
    this.o += 8;
    return v;
  }
  i64(): bigint {
    const v = this.buf.readBigInt64LE(this.o);
    this.o += 8;
    return v;
  }
  u128(): bigint {
    return this.u64() + (this.u64() << 64n);
  }
}

export interface ProtocolConfigAccount {
  admin: PublicKey;
  feeBps: number;
  paused: boolean;
  oracleMaxAgeSecs: bigint;
  allowedBorrowMints: [PublicKey, PublicKey];
  vaultCount: bigint;
  bump: number;
}

export interface RuneVaultAccount {
  collateralMint: PublicKey;
  borrowMint: PublicKey;
  collateralVault: PublicKey;
  liquidityVault: PublicKey;
  collateralDecimals: number;
  borrowDecimals: number;
  maxLtvBps: number;
  liqThresholdBps: number;
  liqBonusBps: number;
  borrowCap: bigint;
  baseRateBps: number;
  kinkUtilBps: number;
  slope1Bps: number;
  slope2Bps: number;
  totalSupplied: bigint;
  totalBorrowed: bigint;
  totalSupplyShares: bigint;
  totalBorrowShares: bigint;
  protocolReserves: bigint;
  borrowIndex: bigint;
  lastAccrualTs: bigint;
  oraclePriceE8: bigint;
  oracleLastUpdated: bigint;
  oracleAuthority: PublicKey;
  bump: number;
  collateralVaultBump: number;
  liquidityVaultBump: number;
}

export interface UserPositionAccount {
  vault: PublicKey;
  owner: PublicKey;
  collateralAmount: bigint;
  borrowShares: bigint;
  supplyShares: bigint;
  bump: number;
}

export function decodeProtocolConfig(data: Buffer): ProtocolConfigAccount {
  const r = new Reader(data);
  return {
    admin: r.pubkey(),
    feeBps: r.u16(),
    paused: r.bool(),
    oracleMaxAgeSecs: r.i64(),
    allowedBorrowMints: [r.pubkey(), r.pubkey()],
    vaultCount: r.u64(),
    bump: r.u8(),
  };
}

export function decodeRuneVault(data: Buffer): RuneVaultAccount {
  const r = new Reader(data);
  return {
    collateralMint: r.pubkey(),
    borrowMint: r.pubkey(),
    collateralVault: r.pubkey(),
    liquidityVault: r.pubkey(),
    collateralDecimals: r.u8(),
    borrowDecimals: r.u8(),
    maxLtvBps: r.u16(),
    liqThresholdBps: r.u16(),
    liqBonusBps: r.u16(),
    borrowCap: r.u64(),
    baseRateBps: r.u16(),
    kinkUtilBps: r.u16(),
    slope1Bps: r.u16(),
    slope2Bps: r.u16(),
    totalSupplied: r.u64(),
    totalBorrowed: r.u64(),
    totalSupplyShares: r.u128(),
    totalBorrowShares: r.u128(),
    protocolReserves: r.u64(),
    borrowIndex: r.u128(),
    lastAccrualTs: r.i64(),
    oraclePriceE8: r.u128(),
    oracleLastUpdated: r.i64(),
    oracleAuthority: r.pubkey(),
    bump: r.u8(),
    collateralVaultBump: r.u8(),
    liquidityVaultBump: r.u8(),
  };
}

export function decodeUserPosition(data: Buffer): UserPositionAccount {
  const r = new Reader(data);
  return {
    vault: r.pubkey(),
    owner: r.pubkey(),
    collateralAmount: r.u64(),
    borrowShares: r.u128(),
    supplyShares: r.u128(),
    bump: r.u8(),
  };
}
