import { PublicKey } from "@solana/web3.js";

/** Program id of the local build. Replace with the deployed id after deployment. */
export const LETCHY_PROGRAM_ID = new PublicKey("DWKTJQp8DFzUGwVdJooZJeWRNYhwyiJdcwLYXzpYXT6k");

export const SEEDS = {
  config: Buffer.from("config"),
  vault: Buffer.from("vault"),
  collateralVault: Buffer.from("collateral_vault"),
  liquidityVault: Buffer.from("liquidity_vault"),
  position: Buffer.from("position"),
} as const;

export const TOKEN_PROGRAM_ID = new PublicKey("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA");
export const TOKEN_2022_PROGRAM_ID = new PublicKey("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb");

export interface Pda {
  address: PublicKey;
  bump: number;
}

function pda(seeds: Buffer[], programId: PublicKey): Pda {
  const [address, bump] = PublicKey.findProgramAddressSync(seeds, programId);
  return { address, bump };
}

/** ProtocolConfig PDA: ["config"]. */
export function findConfigPda(programId: PublicKey = LETCHY_PROGRAM_ID): Pda {
  return pda([SEEDS.config], programId);
}

/** RuneVault PDA: ["vault", collateral_mint, borrow_mint]. */
export function findVaultPda(
  collateralMint: PublicKey,
  borrowMint: PublicKey,
  programId: PublicKey = LETCHY_PROGRAM_ID,
): Pda {
  return pda([SEEDS.vault, collateralMint.toBuffer(), borrowMint.toBuffer()], programId);
}

/** Collateral token account PDA: ["collateral_vault", vault]. */
export function findCollateralVaultPda(vault: PublicKey, programId: PublicKey = LETCHY_PROGRAM_ID): Pda {
  return pda([SEEDS.collateralVault, vault.toBuffer()], programId);
}

/** Liquidity token account PDA: ["liquidity_vault", vault]. */
export function findLiquidityVaultPda(vault: PublicKey, programId: PublicKey = LETCHY_PROGRAM_ID): Pda {
  return pda([SEEDS.liquidityVault, vault.toBuffer()], programId);
}

/** UserPosition PDA: ["position", vault, owner]. */
export function findPositionPda(
  vault: PublicKey,
  owner: PublicKey,
  programId: PublicKey = LETCHY_PROGRAM_ID,
): Pda {
  return pda([SEEDS.position, vault.toBuffer(), owner.toBuffer()], programId);
}

/** All PDAs for one (collateral, borrow) market. */
export function deriveMarketAddresses(
  collateralMint: PublicKey,
  borrowMint: PublicKey,
  programId: PublicKey = LETCHY_PROGRAM_ID,
) {
  const vault = findVaultPda(collateralMint, borrowMint, programId);
  return {
    config: findConfigPda(programId),
    vault,
    collateralVault: findCollateralVaultPda(vault.address, programId),
    liquidityVault: findLiquidityVaultPda(vault.address, programId),
  };
}
