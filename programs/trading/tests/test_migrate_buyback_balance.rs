mod common;

use anchor_lang::{AnchorSerialize, Discriminator};
use common::Env;
use solana_account::Account as SvmAccount;
use solana_keypair::Keypair;
use solana_pubkey::Pubkey;
use solana_signer::Signer;
use trading::state::TradingConfig;

const USDT_ONE: u64 = 1_000_000;

/// Overwrite `env.trading_config`'s on-chain bytes with `cfg` — matching how
/// the still-deployed pre-migration `trading` build left `buyback_budget`
/// nonzero. This is the only way to reconstruct that legacy state inside
/// this harness, since the current `do_split` never writes to
/// `buyback_budget` anymore (mirrors bwc/tests/test_migrate_config.rs's
/// `seed_legacy_config` pattern).
fn seed_legacy_trading_config(env: &mut Env, cfg: &TradingConfig) {
    let mut data = Vec::new();
    data.extend_from_slice(<TradingConfig as Discriminator>::DISCRIMINATOR);
    cfg.serialize(&mut data).unwrap();
    let rent = env.svm.minimum_balance_for_rent_exemption(data.len());
    env.svm
        .set_account(
            env.trading_config,
            SvmAccount { lamports: rent, data, owner: trading::id(), executable: false, rent_epoch: u64::MAX },
        )
        .unwrap();
}

#[test]
fn migrate_moves_the_legacy_earmark_into_buyback_wallet_and_zeroes_the_counter() {
    let mut env = Env::new();
    env.ensure_split_atas();

    // Simulate the pre-migration state a real upgrade would inherit: USDT
    // physically sitting in revenue_wallet, with buyback_budget tracking how
    // much of it is earmarked.
    let revenue_wallet = env.revenue_wallet;
    env.mint_usdt(&revenue_wallet, 280_000 * USDT_ONE);
    let mut cfg: TradingConfig = env.account(&env.trading_config);
    cfg.buyback_budget = 280_000 * USDT_ONE;
    seed_legacy_trading_config(&mut env, &cfg);

    let owner = env.owner.insecure_clone();
    env.migrate_buyback_balance(&owner).expect("migrate_buyback_balance");

    assert_eq!(env.token_balance(&env.buyback_wallet), 280_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.revenue_wallet), 0);
    let after: TradingConfig = env.account(&env.trading_config);
    assert_eq!(after.buyback_budget, 0);
}

#[test]
fn migrate_rejects_a_second_call() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let revenue_wallet = env.revenue_wallet;
    env.mint_usdt(&revenue_wallet, 280_000 * USDT_ONE);
    let mut cfg: TradingConfig = env.account(&env.trading_config);
    cfg.buyback_budget = 280_000 * USDT_ONE;
    seed_legacy_trading_config(&mut env, &cfg);

    let owner = env.owner.insecure_clone();
    env.migrate_buyback_balance(&owner).expect("first migration failed");

    // Force a fresh blockhash — an identical second tx on the same blockhash
    // is rejected by LiteSVM's own replay protection before it ever reaches
    // the program, which isn't the thing under test here.
    env.svm.expire_blockhash();
    let result = env.migrate_buyback_balance(&owner);
    common::assert_err(result, "AmountZero");
}

#[test]
fn non_owner_cannot_migrate() {
    let mut env = Env::new();
    let revenue_wallet = env.revenue_wallet;
    env.mint_usdt(&revenue_wallet, 280_000 * USDT_ONE);
    let mut cfg: TradingConfig = env.account(&env.trading_config);
    cfg.buyback_budget = 280_000 * USDT_ONE;
    seed_legacy_trading_config(&mut env, &cfg);

    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();

    let result = env.migrate_buyback_balance(&attacker);
    common::assert_err(result, "Unauthorized");
}

#[test]
fn migrate_rejects_when_buyback_budget_already_zero() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();

    let result = env.migrate_buyback_balance(&owner);
    common::assert_err(result, "AmountZero");
}

#[test]
fn migrate_creates_buyback_wallet_when_it_does_not_exist_yet() {
    let mut env = Env::new();
    env.ensure_split_atas();

    // Simulate the real staging scenario: buyback_wallet was never created
    // (the already-deployed program's `initialize` predates this account
    // existing at all) — reset it to a non-existent (system-owned, empty)
    // account, same as it would be pre-migration on staging.
    env.svm
        .set_account(
            env.buyback_wallet,
            SvmAccount { lamports: 0, data: vec![], owner: Pubkey::default(), executable: false, rent_epoch: u64::MAX },
        )
        .unwrap();

    let revenue_wallet = env.revenue_wallet;
    env.mint_usdt(&revenue_wallet, 280_000 * USDT_ONE);
    let mut cfg: TradingConfig = env.account(&env.trading_config);
    cfg.buyback_budget = 280_000 * USDT_ONE;
    seed_legacy_trading_config(&mut env, &cfg);

    let owner = env.owner.insecure_clone();
    env.migrate_buyback_balance(&owner).expect("migrate_buyback_balance should create buyback_wallet and migrate funds");

    assert_eq!(env.token_balance(&env.buyback_wallet), 280_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.revenue_wallet), 0);
    let after: TradingConfig = env.account(&env.trading_config);
    assert_eq!(after.buyback_budget, 0);
}
