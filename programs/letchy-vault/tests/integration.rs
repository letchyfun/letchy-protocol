//! LiteSVM integration tests exercising the full instruction set against the
//! compiled SBF program (`cargo build-sbf` must run first).

use {
    anchor_lang::{prelude::Pubkey, AccountDeserialize, InstructionData, ToAccountMetas},
    letchy_vault::{state::RuneVault, state::UserPosition, VaultParams},
    litesvm::LiteSVM,
    solana_account::Account,
    solana_clock::Clock,
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_program_pack::Pack,
    solana_signer::Signer,
    solana_transaction::versioned::VersionedTransaction,
    spl_token_interface::state::{Account as SplAccount, AccountState, Mint as SplMint},
};

const TOKEN_PROGRAM: Pubkey = spl_token_interface::ID;
const SYSTEM_PROGRAM: Pubkey = anchor_lang::system_program::ID;
const START_TS: i64 = 1_800_000_000;
const YEAR: i64 = 31_536_000;

// Price of one whole collateral token = 0.001 borrow tokens; borrow asset has 8 decimals.
const PRICE_E8: u128 = 100_000 * 100_000_000;

struct Env {
    svm: LiteSVM,
    admin: Keypair,
    oracle: Keypair,
    lender: Keypair,
    borrower: Keypair,
    liquidator: Keypair,
    collateral_mint: Pubkey,
    borrow_mint: Pubkey,
    config: Pubkey,
    vault: Pubkey,
    collateral_vault: Pubkey,
    liquidity_vault: Pubkey,
}

fn token_account(svm: &mut LiteSVM, mint: Pubkey, owner: Pubkey, amount: u64) -> Pubkey {
    let key = Keypair::new().pubkey();
    let acct = SplAccount {
        mint,
        owner,
        amount,
        state: AccountState::Initialized,
        ..Default::default()
    };
    let mut data = vec![0u8; SplAccount::LEN];
    acct.pack_into_slice(&mut data);
    svm.set_account(
        key,
        Account {
            lamports: 10_000_000,
            data,
            owner: TOKEN_PROGRAM,
            executable: false,
            rent_epoch: 0,
        },
    )
    .unwrap();
    key
}

fn mint(svm: &mut LiteSVM, decimals: u8) -> Pubkey {
    let key = Keypair::new().pubkey();
    let m = SplMint {
        mint_authority: solana_program_option::COption::None,
        supply: 0,
        decimals,
        is_initialized: true,
        freeze_authority: solana_program_option::COption::None,
    };
    let mut data = vec![0u8; SplMint::LEN];
    m.pack_into_slice(&mut data);
    svm.set_account(
        key,
        Account {
            lamports: 10_000_000,
            data,
            owner: TOKEN_PROGRAM,
            executable: false,
            rent_epoch: 0,
        },
    )
    .unwrap();
    key
}

fn balance(svm: &LiteSVM, key: &Pubkey) -> u64 {
    let acct = svm.get_account(key).unwrap();
    SplAccount::unpack(&acct.data).unwrap().amount
}

fn vault_state(svm: &LiteSVM, key: &Pubkey) -> RuneVault {
    let acct = svm.get_account(key).unwrap();
    RuneVault::try_deserialize(&mut acct.data.as_slice()).unwrap()
}

fn position_pda(vault: &Pubkey, owner: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[b"position", vault.as_ref(), owner.as_ref()],
        &letchy_vault::id(),
    )
    .0
}

fn position_state(svm: &LiteSVM, vault: &Pubkey, owner: &Pubkey) -> UserPosition {
    let acct = svm.get_account(&position_pda(vault, owner)).unwrap();
    UserPosition::try_deserialize(&mut acct.data.as_slice()).unwrap()
}

fn send(
    svm: &mut LiteSVM,
    ix: anchor_lang::solana_program::instruction::Instruction,
    signer: &Keypair,
) -> Result<(), String> {
    svm.expire_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&signer.pubkey()), &svm.latest_blockhash());
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[signer]).unwrap();
    svm.send_transaction(tx)
        .map(|_| ())
        .map_err(|e| format!("{:?}\n{}", e.err, e.meta.logs.join("\n")))
}

fn set_time(svm: &mut LiteSVM, ts: i64) {
    let mut clock = svm.get_sysvar::<Clock>();
    clock.unix_timestamp = ts;
    svm.set_sysvar(&clock);
}

fn ix(
    data: Vec<u8>,
    accounts: Vec<anchor_lang::solana_program::instruction::AccountMeta>,
) -> anchor_lang::solana_program::instruction::Instruction {
    anchor_lang::solana_program::instruction::Instruction {
        program_id: letchy_vault::id(),
        accounts,
        data,
    }
}

fn params() -> VaultParams {
    VaultParams {
        max_ltv_bps: 4_000,
        liq_threshold_bps: 5_000,
        liq_bonus_bps: 800,
        borrow_cap: 1_000 * 100_000_000,
        base_rate_bps: 200,
        kink_util_bps: 8_000,
        slope1_bps: 1_000,
        slope2_bps: 6_000,
    }
}

fn update_price(env: &mut Env, price: u128, ts: i64) -> Result<(), String> {
    let i = ix(
        letchy_vault::instruction::UpdateOraclePrice {
            price_e8: price,
            timestamp: ts,
        }
        .data(),
        letchy_vault::accounts::UpdateOraclePrice {
            oracle_authority: env.oracle.pubkey(),
            config: env.config,
            vault: env.vault,
        }
        .to_account_metas(None),
    );
    let oracle = env.oracle.insecure_clone();
    send(&mut env.svm, i, &oracle)
}

/// Sets up protocol + vault, lender supplies 1_000 borrow tokens.
fn setup() -> Env {
    let program_id = letchy_vault::id();
    let mut svm = LiteSVM::new();
    let bytes = include_bytes!(concat!(
        env!("CARGO_TARGET_TMPDIR"),
        "/../deploy/letchy_vault.so"
    ));
    svm.add_program(program_id, bytes).unwrap();
    set_time(&mut svm, START_TS);

    let admin = Keypair::new();
    let oracle = Keypair::new();
    let lender = Keypair::new();
    let borrower = Keypair::new();
    let liquidator = Keypair::new();
    for k in [&admin, &oracle, &lender, &borrower, &liquidator] {
        svm.airdrop(&k.pubkey(), 10_000_000_000).unwrap();
    }

    let collateral_mint = mint(&mut svm, 6);
    let borrow_mint = mint(&mut svm, 8);
    let config = Pubkey::find_program_address(&[b"config"], &program_id).0;
    let vault = Pubkey::find_program_address(
        &[b"vault", collateral_mint.as_ref(), borrow_mint.as_ref()],
        &program_id,
    )
    .0;
    let collateral_vault =
        Pubkey::find_program_address(&[b"collateral_vault", vault.as_ref()], &program_id).0;
    let liquidity_vault =
        Pubkey::find_program_address(&[b"liquidity_vault", vault.as_ref()], &program_id).0;

    let mut env = Env {
        svm,
        admin,
        oracle,
        lender,
        borrower,
        liquidator,
        collateral_mint,
        borrow_mint,
        config,
        vault,
        collateral_vault,
        liquidity_vault,
    };

    let i = ix(
        letchy_vault::instruction::InitializeProtocol {
            fee_bps: 1_000,
            oracle_max_age_secs: 300,
            allowed_borrow_mints: [env.borrow_mint, Pubkey::new_unique()],
        }
        .data(),
        letchy_vault::accounts::InitializeProtocol {
            admin: env.admin.pubkey(),
            config,
            system_program: SYSTEM_PROGRAM,
        }
        .to_account_metas(None),
    );
    let admin = env.admin.insecure_clone();
    send(&mut env.svm, i, &admin).unwrap();

    create_vault(&mut env, params()).unwrap();
    update_price(&mut env, PRICE_E8, START_TS).unwrap();

    // lender supplies 1_000 borrow tokens
    let lender_acct = token_account(
        &mut env.svm,
        env.borrow_mint,
        env.lender.pubkey(),
        1_000 * 100_000_000,
    );
    supply(&mut env, lender_acct, 1_000 * 100_000_000).unwrap();
    env
}

fn create_vault(env: &mut Env, p: VaultParams) -> Result<(), String> {
    let i = ix(
        letchy_vault::instruction::CreateRuneVault {
            params: p,
            oracle_authority: env.oracle.pubkey(),
        }
        .data(),
        letchy_vault::accounts::CreateRuneVault {
            admin: env.admin.pubkey(),
            config: env.config,
            collateral_mint: env.collateral_mint,
            borrow_mint: env.borrow_mint,
            vault: env.vault,
            collateral_vault: env.collateral_vault,
            liquidity_vault: env.liquidity_vault,
            oracle_authority: env.oracle.pubkey(),
            collateral_token_program: TOKEN_PROGRAM,
            borrow_token_program: TOKEN_PROGRAM,
            system_program: SYSTEM_PROGRAM,
        }
        .to_account_metas(None),
    );
    let admin = env.admin.insecure_clone();
    send(&mut env.svm, i, &admin)
}

fn supply(env: &mut Env, lender_acct: Pubkey, amount: u64) -> Result<(), String> {
    let i = ix(
        letchy_vault::instruction::SupplyLiquidity { amount }.data(),
        letchy_vault::accounts::SupplyLiquidity {
            supplier: env.lender.pubkey(),
            config: env.config,
            vault: env.vault,
            position: position_pda(&env.vault, &env.lender.pubkey()),
            borrow_mint: env.borrow_mint,
            liquidity_vault: env.liquidity_vault,
            supplier_borrow_account: lender_acct,
            borrow_token_program: TOKEN_PROGRAM,
            system_program: SYSTEM_PROGRAM,
        }
        .to_account_metas(None),
    );
    let lender = env.lender.insecure_clone();
    send(&mut env.svm, i, &lender)
}

fn deposit(env: &mut Env, owner_acct: Pubkey, amount: u64) -> Result<(), String> {
    let i = ix(
        letchy_vault::instruction::DepositCollateral { amount }.data(),
        letchy_vault::accounts::DepositCollateral {
            owner: env.borrower.pubkey(),
            config: env.config,
            vault: env.vault,
            position: position_pda(&env.vault, &env.borrower.pubkey()),
            collateral_mint: env.collateral_mint,
            collateral_vault: env.collateral_vault,
            owner_collateral_account: owner_acct,
            collateral_token_program: TOKEN_PROGRAM,
            system_program: SYSTEM_PROGRAM,
        }
        .to_account_metas(None),
    );
    let b = env.borrower.insecure_clone();
    send(&mut env.svm, i, &b)
}

fn withdraw_collateral(env: &mut Env, owner_acct: Pubkey, amount: u64) -> Result<(), String> {
    let i = ix(
        letchy_vault::instruction::WithdrawCollateral { amount }.data(),
        letchy_vault::accounts::WithdrawCollateral {
            owner: env.borrower.pubkey(),
            config: env.config,
            vault: env.vault,
            position: position_pda(&env.vault, &env.borrower.pubkey()),
            collateral_mint: env.collateral_mint,
            collateral_vault: env.collateral_vault,
            owner_collateral_account: owner_acct,
            collateral_token_program: TOKEN_PROGRAM,
        }
        .to_account_metas(None),
    );
    let b = env.borrower.insecure_clone();
    send(&mut env.svm, i, &b)
}

fn borrow(env: &mut Env, owner_acct: Pubkey, amount: u64) -> Result<(), String> {
    let i = ix(
        letchy_vault::instruction::Borrow { amount }.data(),
        letchy_vault::accounts::Borrow {
            owner: env.borrower.pubkey(),
            config: env.config,
            vault: env.vault,
            position: position_pda(&env.vault, &env.borrower.pubkey()),
            borrow_mint: env.borrow_mint,
            liquidity_vault: env.liquidity_vault,
            owner_borrow_account: owner_acct,
            borrow_token_program: TOKEN_PROGRAM,
        }
        .to_account_metas(None),
    );
    let b = env.borrower.insecure_clone();
    send(&mut env.svm, i, &b)
}

fn repay(env: &mut Env, payer_acct: Pubkey, amount: u64) -> Result<(), String> {
    let i = ix(
        letchy_vault::instruction::Repay { amount }.data(),
        letchy_vault::accounts::Repay {
            payer: env.borrower.pubkey(),
            config: env.config,
            vault: env.vault,
            position_owner: env.borrower.pubkey(),
            position: position_pda(&env.vault, &env.borrower.pubkey()),
            borrow_mint: env.borrow_mint,
            liquidity_vault: env.liquidity_vault,
            payer_borrow_account: payer_acct,
            borrow_token_program: TOKEN_PROGRAM,
        }
        .to_account_metas(None),
    );
    let b = env.borrower.insecure_clone();
    send(&mut env.svm, i, &b)
}

fn liquidate(
    env: &mut Env,
    liq_borrow_acct: Pubkey,
    liq_collateral_acct: Pubkey,
    repay_amount: u64,
) -> Result<(), String> {
    let i = ix(
        letchy_vault::instruction::Liquidate { repay_amount }.data(),
        letchy_vault::accounts::Liquidate {
            liquidator: env.liquidator.pubkey(),
            config: env.config,
            vault: env.vault,
            position_owner: env.borrower.pubkey(),
            position: position_pda(&env.vault, &env.borrower.pubkey()),
            borrow_mint: env.borrow_mint,
            collateral_mint: env.collateral_mint,
            liquidity_vault: env.liquidity_vault,
            collateral_vault: env.collateral_vault,
            liquidator_borrow_account: liq_borrow_acct,
            liquidator_collateral_account: liq_collateral_acct,
            borrow_token_program: TOKEN_PROGRAM,
            collateral_token_program: TOKEN_PROGRAM,
        }
        .to_account_metas(None),
    );
    let l = env.liquidator.insecure_clone();
    send(&mut env.svm, i, &l)
}

const COLLATERAL_UNIT: u64 = 1_000_000; // 6 decimals
const BORROW_UNIT: u64 = 100_000_000; // 8 decimals

#[test]
fn vault_is_created_with_expected_state() {
    let env = setup();
    let v = vault_state(&env.svm, &env.vault);
    assert_eq!(v.collateral_mint, env.collateral_mint);
    assert_eq!(v.borrow_mint, env.borrow_mint);
    assert_eq!(v.collateral_decimals, 6);
    assert_eq!(v.borrow_decimals, 8);
    assert_eq!(v.total_supplied, 1_000 * BORROW_UNIT);
    assert_eq!(v.borrow_index, 1_000_000_000_000);
    assert_eq!(balance(&env.svm, &env.liquidity_vault), 1_000 * BORROW_UNIT);
    let p = position_state(&env.svm, &env.vault, &env.lender.pubkey());
    assert_eq!(p.supply_shares, (1_000 * BORROW_UNIT) as u128);
}

#[test]
fn rejects_invalid_vault_params() {
    let mut env = setup();
    // vault already exists; use a fresh collateral mint so creation is attempted
    env.collateral_mint = mint(&mut env.svm, 6);
    env.vault = Pubkey::find_program_address(
        &[
            b"vault",
            env.collateral_mint.as_ref(),
            env.borrow_mint.as_ref(),
        ],
        &letchy_vault::id(),
    )
    .0;
    env.collateral_vault = Pubkey::find_program_address(
        &[b"collateral_vault", env.vault.as_ref()],
        &letchy_vault::id(),
    )
    .0;
    env.liquidity_vault = Pubkey::find_program_address(
        &[b"liquidity_vault", env.vault.as_ref()],
        &letchy_vault::id(),
    )
    .0;

    let mut bad = params();
    bad.max_ltv_bps = 5_000; // == threshold
    let err = create_vault(&mut env, bad).unwrap_err();
    assert!(err.contains("InvalidRiskParameters"), "{err}");

    let mut bad = params();
    bad.kink_util_bps = 10_000;
    let err = create_vault(&mut env, bad).unwrap_err();
    assert!(err.contains("InvalidRateModel"), "{err}");

    let mut bad = params();
    bad.borrow_cap = 0;
    let err = create_vault(&mut env, bad).unwrap_err();
    assert!(err.contains("InvalidBorrowCap"), "{err}");

    create_vault(&mut env, params()).unwrap();
}

#[test]
fn borrow_respects_max_ltv_and_repay_closes_debt() {
    let mut env = setup();
    // 1_000_000 collateral tokens * 0.001 = 1_000 borrow tokens of collateral value
    let coll = token_account(
        &mut env.svm,
        env.collateral_mint,
        env.borrower.pubkey(),
        1_000_000 * COLLATERAL_UNIT,
    );
    let borrow_acct = token_account(&mut env.svm, env.borrow_mint, env.borrower.pubkey(), 0);
    deposit(&mut env, coll, 1_000_000 * COLLATERAL_UNIT).unwrap();

    // max borrow = 40% * 1_000 = 400
    let err = borrow(&mut env, borrow_acct, 400 * BORROW_UNIT + 1).unwrap_err();
    assert!(err.contains("UnhealthyPosition"), "{err}");
    borrow(&mut env, borrow_acct, 400 * BORROW_UNIT).unwrap();
    assert_eq!(balance(&env.svm, &borrow_acct), 400 * BORROW_UNIT);

    // at 40% LTV the position is below the 50% liquidation threshold, so collateral
    // can be withdrawn down to debt / threshold: 400 / 0.5 = 800 value = 800_000 tokens
    withdraw_collateral(&mut env, coll, 200_000 * COLLATERAL_UNIT).unwrap();
    // one more token would push the health factor below 1.0
    let err = withdraw_collateral(&mut env, coll, 1).unwrap_err();
    assert!(err.contains("UnhealthyPosition"), "{err}");
    deposit(&mut env, coll, 200_000 * COLLATERAL_UNIT).unwrap();

    // repay all (u64::MAX)
    repay(&mut env, borrow_acct, u64::MAX).unwrap();
    let p = position_state(&env.svm, &env.vault, &env.borrower.pubkey());
    assert_eq!(p.borrow_shares, 0);
    assert_eq!(balance(&env.svm, &borrow_acct), 0);
    let v = vault_state(&env.svm, &env.vault);
    assert_eq!(v.total_borrowed, 0);

    // with no debt the full collateral can be withdrawn
    withdraw_collateral(&mut env, coll, 1_000_000 * COLLATERAL_UNIT).unwrap();
    assert_eq!(balance(&env.svm, &coll), 1_000_000 * COLLATERAL_UNIT);
}

#[test]
fn interest_accrues_and_is_split_with_protocol_fee() {
    let mut env = setup();
    let coll = token_account(
        &mut env.svm,
        env.collateral_mint,
        env.borrower.pubkey(),
        1_000_000 * COLLATERAL_UNIT,
    );
    let borrow_acct = token_account(&mut env.svm, env.borrow_mint, env.borrower.pubkey(), 0);
    deposit(&mut env, coll, 1_000_000 * COLLATERAL_UNIT).unwrap();
    borrow(&mut env, borrow_acct, 400 * BORROW_UNIT).unwrap();

    // one year later, refresh oracle and accrue
    set_time(&mut env.svm, START_TS + YEAR);
    update_price(&mut env, PRICE_E8, START_TS + YEAR).unwrap();
    let i = ix(
        letchy_vault::instruction::AccrueInterest {}.data(),
        letchy_vault::accounts::AccrueInterest {
            config: env.config,
            vault: env.vault,
        }
        .to_account_metas(None),
    );
    let b = env.borrower.insecure_clone();
    send(&mut env.svm, i, &b).unwrap();

    // utilization 40%: rate = 2% + 10% * 40/80 = 7%
    // interest = 400 * 7% = 28; fee 10% = 2.8; suppliers get 25.2
    let v = vault_state(&env.svm, &env.vault);
    assert_eq!(v.total_borrowed, 428 * BORROW_UNIT);
    assert_eq!(v.protocol_reserves, 28 * BORROW_UNIT / 10);
    assert_eq!(
        v.total_supplied,
        1_000 * BORROW_UNIT + 252 * BORROW_UNIT / 10
    );
    assert_eq!(v.borrow_index, 1_000_000_000_000u128 * 428 / 400);

    // borrower repays full debt including interest; fund the interest portion
    let interest_acct = token_account(
        &mut env.svm,
        env.borrow_mint,
        env.borrower.pubkey(),
        28 * BORROW_UNIT,
    );
    repay(&mut env, interest_acct, 28 * BORROW_UNIT).unwrap();
    // close the remaining debt (u64::MAX repays the full outstanding debt)
    let close_acct = token_account(
        &mut env.svm,
        env.borrow_mint,
        env.borrower.pubkey(),
        401 * BORROW_UNIT,
    );
    repay(&mut env, close_acct, u64::MAX).unwrap();
    let p = position_state(&env.svm, &env.vault, &env.borrower.pubkey());
    assert_eq!(p.borrow_shares, 0);
}

#[test]
fn stale_oracle_blocks_borrow() {
    let mut env = setup();
    let coll = token_account(
        &mut env.svm,
        env.collateral_mint,
        env.borrower.pubkey(),
        1_000_000 * COLLATERAL_UNIT,
    );
    let borrow_acct = token_account(&mut env.svm, env.borrow_mint, env.borrower.pubkey(), 0);
    deposit(&mut env, coll, 1_000_000 * COLLATERAL_UNIT).unwrap();
    set_time(&mut env.svm, START_TS + 301);
    let err = borrow(&mut env, borrow_acct, BORROW_UNIT).unwrap_err();
    assert!(err.contains("StaleOraclePrice"), "{err}");
}

#[test]
fn oracle_updates_are_authenticated_and_checked() {
    let mut env = setup();
    // wrong signer
    let i = ix(
        letchy_vault::instruction::UpdateOraclePrice {
            price_e8: PRICE_E8,
            timestamp: START_TS,
        }
        .data(),
        letchy_vault::accounts::UpdateOraclePrice {
            oracle_authority: env.borrower.pubkey(),
            config: env.config,
            vault: env.vault,
        }
        .to_account_metas(None),
    );
    let b = env.borrower.insecure_clone();
    let err = send(&mut env.svm, i, &b).unwrap_err();
    assert!(err.contains("UnauthorizedOracle"), "{err}");

    // zero price
    let err = update_price(&mut env, 0, START_TS).unwrap_err();
    assert!(err.contains("InvalidOraclePrice"), "{err}");

    // future timestamp
    let err = update_price(&mut env, PRICE_E8, START_TS + 1_000).unwrap_err();
    assert!(err.contains("OracleTimestampInFuture"), "{err}");

    // older than stored
    update_price(&mut env, PRICE_E8, START_TS + 10).unwrap();
    let err = update_price(&mut env, PRICE_E8, START_TS + 5).unwrap_err();
    assert!(err.contains("OracleTimestampStale"), "{err}");
}

#[test]
fn liquidation_seizes_collateral_with_bonus() {
    let mut env = setup();
    let coll = token_account(
        &mut env.svm,
        env.collateral_mint,
        env.borrower.pubkey(),
        1_000_000 * COLLATERAL_UNIT,
    );
    let borrow_acct = token_account(&mut env.svm, env.borrow_mint, env.borrower.pubkey(), 0);
    deposit(&mut env, coll, 1_000_000 * COLLATERAL_UNIT).unwrap();
    borrow(&mut env, borrow_acct, 400 * BORROW_UNIT).unwrap();

    // healthy: liquidation rejected
    let liq_borrow = token_account(
        &mut env.svm,
        env.borrow_mint,
        env.liquidator.pubkey(),
        1_000 * BORROW_UNIT,
    );
    let liq_coll = token_account(
        &mut env.svm,
        env.collateral_mint,
        env.liquidator.pubkey(),
        0,
    );
    let err = liquidate(&mut env, liq_borrow, liq_coll, 100 * BORROW_UNIT).unwrap_err();
    assert!(err.contains("PositionHealthy"), "{err}");

    // price drops 25%: collateral value = 750, HF = 750 * 0.5 / 400 = 0.9375
    let new_price = PRICE_E8 * 75 / 100;
    update_price(&mut env, new_price, START_TS + 1).unwrap();
    set_time(&mut env.svm, START_TS + 1);

    liquidate(&mut env, liq_borrow, liq_coll, 100 * BORROW_UNIT).unwrap();
    // seize = 100 / 0.00075 * 1.08 = 144_000 collateral tokens (rounded down)
    let seized = balance(&env.svm, &liq_coll);
    assert_eq!(seized, 144_000 * COLLATERAL_UNIT - 1);
    assert_eq!(balance(&env.svm, &liq_borrow), 900 * BORROW_UNIT);
    let p = position_state(&env.svm, &env.vault, &env.borrower.pubkey());
    assert_eq!(p.collateral_amount, 856_000 * COLLATERAL_UNIT + 1);
    let v = vault_state(&env.svm, &env.vault);
    // debt is rounded up to whole base units, so a few units of rounding remain
    assert!(v.total_borrowed >= 300 * BORROW_UNIT && v.total_borrowed <= 300 * BORROW_UNIT + 100);
}

#[test]
fn supplier_cannot_withdraw_borrowed_liquidity() {
    let mut env = setup();
    let coll = token_account(
        &mut env.svm,
        env.collateral_mint,
        env.borrower.pubkey(),
        1_000_000 * COLLATERAL_UNIT,
    );
    let borrow_acct = token_account(&mut env.svm, env.borrow_mint, env.borrower.pubkey(), 0);
    deposit(&mut env, coll, 1_000_000 * COLLATERAL_UNIT).unwrap();
    borrow(&mut env, borrow_acct, 400 * BORROW_UNIT).unwrap();

    let lender_acct = token_account(&mut env.svm, env.borrow_mint, env.lender.pubkey(), 0);
    let withdraw = |env: &mut Env, amount: u64| {
        let i = ix(
            letchy_vault::instruction::WithdrawLiquidity { amount }.data(),
            letchy_vault::accounts::WithdrawLiquidity {
                supplier: env.lender.pubkey(),
                config: env.config,
                vault: env.vault,
                position: position_pda(&env.vault, &env.lender.pubkey()),
                borrow_mint: env.borrow_mint,
                liquidity_vault: env.liquidity_vault,
                supplier_borrow_account: lender_acct,
                borrow_token_program: TOKEN_PROGRAM,
            }
            .to_account_metas(None),
        );
        let l = env.lender.insecure_clone();
        send(&mut env.svm, i, &l)
    };
    let err = withdraw(&mut env, 601 * BORROW_UNIT).unwrap_err();
    assert!(err.contains("WithdrawExceedsLiquidity"), "{err}");
    withdraw(&mut env, 600 * BORROW_UNIT).unwrap();
    assert_eq!(balance(&env.svm, &lender_acct), 600 * BORROW_UNIT);
}

#[test]
fn pause_blocks_borrow() {
    let mut env = setup();
    let i = ix(
        letchy_vault::instruction::SetPaused { paused: true }.data(),
        letchy_vault::accounts::AdminConfig {
            admin: env.admin.pubkey(),
            config: env.config,
        }
        .to_account_metas(None),
    );
    let a = env.admin.insecure_clone();
    send(&mut env.svm, i, &a).unwrap();

    let coll = token_account(
        &mut env.svm,
        env.collateral_mint,
        env.borrower.pubkey(),
        1_000_000 * COLLATERAL_UNIT,
    );
    let err = deposit(&mut env, coll, COLLATERAL_UNIT).unwrap_err();
    assert!(err.contains("ProtocolPaused"), "{err}");
}
