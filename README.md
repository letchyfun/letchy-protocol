# Letchy Protocol

Letchy is an isolated lending protocol on Solana for graduated Etchy Runes. Each
Rune has its own lending vault against a single borrow asset (WBTC or USDC).
Collateral, liquidity, debt accounting, risk parameters and oracle price are all
scoped to one vault, so a shortfall in one vault cannot draw on another.

This repository contains:

- `programs/letchy-vault` — the Anchor program.
- `sdk` — `@letchy-protocol/sdk`, a TypeScript SDK with PDA helpers, instruction
  builders, account decoders, market configs and math matching the program.
- `idl/letchy_vault.json` — the program IDL.

The program has not been deployed or audited.

Website: [letchy.fun](https://letchy.fun) · Contact: [dev@letchy.fun](mailto:dev@letchy.fun)

## Architecture

### Accounts

| Account | Seeds | Purpose |
| --- | --- | --- |
| `ProtocolConfig` | `["config"]` | Admin, protocol fee (bps of interest), pause flag, oracle staleness window, allowed borrow mints. |
| `RuneVault` | `["vault", collateral_mint, borrow_mint]` | One isolated market per Rune and borrow asset. |
| Collateral token account | `["collateral_vault", vault]` | Holds deposited Rune collateral; authority is the vault PDA. |
| Liquidity token account | `["liquidity_vault", vault]` | Holds supplied borrow-asset liquidity; authority is the vault PDA. |
| `UserPosition` | `["position", vault, owner]` | A user's collateral, borrow shares and supply shares in one vault. |

`RuneVault` stores the collateral and borrow mints and their vault token
accounts, risk parameters (`max_ltv_bps`, `liq_threshold_bps`,
`liq_bonus_bps`, `borrow_cap`), the rate model (`base_rate_bps`,
`kink_util_bps`, `slope1_bps`, `slope2_bps`), accounting state
(`total_supplied`, `total_borrowed`, supply and borrow share totals,
`protocol_reserves`, `borrow_index`, `last_accrual_ts`) and oracle state
(`oracle_price_e8`, `oracle_last_updated`, `oracle_authority`).

Both SPL Token and Token-2022 mints are supported through the token interface.
Mints with transfer-fee or other balance-altering extensions are not supported.

### Instructions

| Instruction | Notes |
| --- | --- |
| `initialize_protocol` | Creates `ProtocolConfig`. |
| `set_paused`, `set_fee_bps` | Admin. |
| `create_rune_vault` | Admin. Validates `0 < max_ltv < liq_threshold < 10_000`, bonus bounds, `(1 + bonus) * liq_threshold <= 1`, `0 < kink < 10_000`, rate cap, `borrow_cap > 0`, and that the borrow mint is allowed. |
| `update_vault_params` | Admin. Accrues interest under the old rate model first. |
| `collect_reserves` | Admin. Withdraws accrued protocol reserves. |
| `update_oracle_price` | Oracle authority. Rejects zero prices, timestamps in the future, timestamps older than the stored price, and prices outside the staleness window. |
| `set_oracle_authority` | Admin. |
| `accrue_interest` | Permissionless. |
| `supply_liquidity`, `withdraw_liquidity` | Share-based supplier accounting. Withdrawals are limited by unborrowed liquidity. Pass `u64::MAX` to withdraw everything. |
| `deposit_collateral`, `withdraw_collateral` | A withdrawal that leaves debt must keep health factor >= 1.0 and requires a fresh price. |
| `borrow` | Accrues interest, requires a fresh price, `LTV <= max_ltv`, `total_borrowed <= borrow_cap`, and available liquidity. |
| `repay` | Anyone may repay for a position. Pass `u64::MAX` to repay in full; the transfer is capped at the outstanding debt. |
| `liquidate` | Requires health factor < 1.0 and a fresh price. |

While paused, `supply_liquidity`, `deposit_collateral` and `borrow` are
rejected; withdrawals, repayments and liquidations remain available.

## Interest rate model

Utilization `U = total_borrowed / total_supplied`. The annual borrow rate is a
two-slope curve with a kink at `U*`:

```
U <= U*:  r(U) = base + slope1 * U / U*
U >  U*:  r(U) = base + slope1 + slope2 * (U - U*) / (1 - U*)
```

Interest accrues linearly with time:

```
interest = total_borrowed * r(U) * elapsed / (10_000 * 31_536_000)
```

Interest is added to `total_borrowed`. The protocol fee share
(`fee_bps`) is added to `protocol_reserves`; the rest is added to
`total_supplied`, which raises the value of supply shares. The borrow index
grows by `total_borrowed_after / total_borrowed_before`, and a position's debt is
`borrow_shares * borrow_index / 1e12`, rounded up.

Default market rate model: base 2%, slope1 10%, kink 80%, slope2 60%
(12% at the kink, 72% at 100% utilization).

Supply rate: `borrow_rate * U * (1 - fee_bps / 10_000)`.

All arithmetic uses checked integer math; share conversions round in favour of
the vault.

## Prices, LTV and health

`oracle_price_e8` is the price of one whole collateral token denominated in
borrow-asset base units, scaled by 1e8. For example, a Rune priced at
1.763e-7 WBTC with WBTC at 8 decimals is `17.63 * 1e8 = 1_763_000_000`.

```
collateral_value = collateral_amount * oracle_price_e8 / (10^collateral_decimals * 1e8)
LTV              = debt / collateral_value
health_factor    = collateral_value * liq_threshold / debt
liquidation_price: the collateral price at which health_factor = 1
```

Risk-increasing actions and liquidations reject prices older than
`oracle_max_age_secs`.

## Liquidation

A position is liquidatable when `health_factor < 1.0`, i.e.
`collateral_value * liq_threshold_bps < debt * 10_000`. A liquidator repays up to
`repay_amount` of the debt (capped at the debt) and receives collateral worth
the repayment plus `liq_bonus_bps`:

```
seize = repay_amount / price * (1 + liq_bonus_bps / 10_000)
```

If the computed seize exceeds the position's collateral, all remaining
collateral is seized and the repayment is reduced proportionally. There is no
close factor.

## Markets

The SDK ships configs for five graduated Etchy Rune markets:

| Market | Collateral mint | Max LTV | Liq. threshold | Liq. bonus |
| --- | --- | --- | --- | --- |
| ETCHY | `GM8EysYT8NRSsoULdeYShbRsUdhoUoiB9EN4eW3YETCH` | 40% | 50% | 8% |
| LAURA | `CEiGQGYpAtgP6X6RSusNg17UBEAYgWBnzsNegLyTETCH` | 35% | 45% | 10% |
| OPCAT | `BJL6UgRceGFc5JVtX7EPrVQdCbertqNtyVdAFWyHETCH` | 30% | 40% | 10% |
| BCAT | `AVgi5hmrcp5Qb1VS5tWgqc3i7v51DySWPqRSa1cQETCH` | 25% | 35% | 12% |
| INSCRIBOOR | `3WYmcE3JC61otswaiD1nJw9zg8etxtrYWHRqsxm8ETCH` | 25% | 35% | 12% |

Borrow caps are set per vault at creation, in borrow-asset base units.

## Build and test

Requirements: Rust 1.89, Solana CLI with `cargo-build-sbf`, Anchor CLI 1.2.x,
Node.js 20+.

```bash
# Program (SBF build, then unit + LiteSVM integration tests)
cargo build-sbf --manifest-path programs/letchy-vault/Cargo.toml
cargo test

# IDL
anchor build

# SDK
cd sdk
npm install
npm test        # tsc --noEmit + node:test suite
npm run build
```

The integration tests load `target/deploy/letchy_vault.so`, so run
`cargo build-sbf` before `cargo test`.

## Program ID

The program id in `Anchor.toml` belongs to a freshly generated keypair that is
not committed. It will change if the program is deployed with a different
keypair; update `declare_id!`, `Anchor.toml` and `LETCHY_PROGRAM_ID` in the SDK.

## License

MIT
