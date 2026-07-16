mod common;

use common::Env;
use solana_keypair::Keypair;
use solana_signer::Signer;
use trading::constants::{BUYBACK_THRESHOLD, MAX_AUTO_SPLITS};
use trading::state::TradingConfig;

const USDT_ONE: u64 = 1_000_000;

fn fund_depositor(env: &mut Env, depositor: &Keypair, usdt_amount: u64) -> solana_pubkey::Pubkey {
    env.svm.airdrop(&depositor.pubkey(), 10_000_000_000).unwrap();
    let usdt_mint = env.usdt_mint;
    let depositor_usdt = env.create_ata(&usdt_mint, &depositor.pubkey());
    env.mint_usdt(&depositor_usdt, usdt_amount);
    depositor_usdt
}

#[test]
fn deposit_below_threshold_lands_in_revenue_treasury_without_splitting() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let depositor = Keypair::new();
    fund_depositor(&mut env, &depositor, 1_000 * USDT_ONE);

    env.deposit_revenue(&depositor, 1_000 * USDT_ONE).expect("deposit_revenue");

    assert_eq!(env.token_balance(&env.revenue_wallet), 1_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.buyback_wallet), 0);
    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.cumulative_revenue, 1_000 * USDT_ONE);
    assert_eq!(config.buyback_events, 0);
    assert_eq!(config.buyback_budget, 0);
}

#[test]
fn deposit_crossing_400k_auto_splits_using_governed_ratio() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let depositor = Keypair::new();
    fund_depositor(&mut env, &depositor, 400_000 * USDT_ONE);

    env.deposit_revenue(&depositor, 400_000 * USDT_ONE).expect("deposit_revenue");

    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.buyback_events, 1);
    // Default governed split is 70/20/10 — the buyback tranche now physically
    // leaves to its own buyback_wallet account, same as ops/agents.
    assert_eq!(env.token_balance(&env.buyback_wallet), 280_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.ops_usdt_ata()), 40_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.commission_usdt_ata()), 80_000 * USDT_ONE);
    // All three tranches left — revenue_wallet is fully drained.
    assert_eq!(env.token_balance(&env.revenue_wallet), 0);
}

#[test]
fn deposit_caps_at_max_auto_splits_and_leaves_remainder_unsplit() {
    let tranches = MAX_AUTO_SPLITS as u64 + 1; // one more than the cap allows in one call
    let deposit_amount = tranches * BUYBACK_THRESHOLD;

    let mut env = Env::new();
    env.ensure_split_atas();
    let depositor = Keypair::new();
    fund_depositor(&mut env, &depositor, deposit_amount);

    env.deposit_revenue(&depositor, deposit_amount).expect("deposit_revenue");

    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.buyback_events, MAX_AUTO_SPLITS as u32); // capped, not tranches
    assert_eq!(env.token_balance(&env.buyback_wallet), MAX_AUTO_SPLITS as u64 * 280_000 * USDT_ONE);
    assert_eq!(config.cumulative_revenue, deposit_amount);

    // The buyback tranche no longer stays inside revenue_wallet, so its own
    // balance IS the unsplit residual directly.
    let unsplit = env.token_balance(&env.revenue_wallet);
    assert_eq!(unsplit, BUYBACK_THRESHOLD);
}

#[test]
fn deposit_rejects_when_paused() {
    let mut env = Env::new();
    env.ensure_split_atas();
    env.pause(true).expect("pause");

    let depositor = Keypair::new();
    fund_depositor(&mut env, &depositor, 1_000 * USDT_ONE);

    let result = env.deposit_revenue(&depositor, 1_000 * USDT_ONE);
    common::assert_err(result, "Paused");
}

#[test]
fn zero_amount_below_threshold_is_a_true_noop() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let depositor = Keypair::new();
    // Zero-amount calls still need an existing (possibly empty) depositor ATA
    // — the account constraint deserializes it regardless of amount.
    let depositor_usdt = fund_depositor(&mut env, &depositor, 1_000 * USDT_ONE);

    env.deposit_revenue(&depositor, 0).expect("zero-amount deposit_revenue");

    assert_eq!(env.token_balance(&env.revenue_wallet), 0);
    assert_eq!(env.token_balance(&depositor_usdt), 1_000 * USDT_ONE);
    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.cumulative_revenue, 0);
    assert_eq!(config.buyback_events, 0);
    assert_eq!(config.buyback_budget, 0);
}

#[test]
fn zero_amount_at_threshold_runs_pending_split_without_recognizing_new_revenue() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let depositor = Keypair::new();
    fund_depositor(&mut env, &depositor, 0);
    // Simulate USDT reaching revenue_wallet outside deposit_revenue entirely
    // (e.g. a stray direct SPL transfer to the PDA) — cumulative_revenue
    // never moved, so the balance already sits at $400K unsplit with no
    // deposit_revenue call ever having run.
    let revenue_wallet = env.revenue_wallet;
    env.mint_usdt(&revenue_wallet, 400_000 * USDT_ONE);

    env.deposit_revenue(&depositor, 0).expect("zero-amount deposit_revenue");

    let config: TradingConfig = env.account(&env.trading_config);
    // The split ran (a keeper's amount=0 call re-triggers do_split against the
    // real balance)...
    assert_eq!(config.buyback_events, 1);
    assert_eq!(env.token_balance(&env.buyback_wallet), 280_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.ops_usdt_ata()), 40_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.commission_usdt_ata()), 80_000 * USDT_ONE);
    // ...but amount=0 itself is never "recognized" as revenue — no
    // cumulative_revenue bump, since the depositor deposited nothing new.
    assert_eq!(config.cumulative_revenue, 0);
}

#[test]
fn deposit_accumulates_across_multiple_calls_before_crossing_threshold() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let depositor = Keypair::new();
    // Two different amounts (not two identical calls) — LiteSVM dedups
    // transactions by signature, and an identical instruction from the same
    // signer against an unchanged blockhash would produce an identical
    // signature, so the second call would spuriously fail as
    // AlreadyProcessed rather than exercising real second-deposit behavior.
    fund_depositor(&mut env, &depositor, 2_500 * USDT_ONE);

    env.deposit_revenue(&depositor, 1_000 * USDT_ONE).expect("first deposit");
    env.deposit_revenue(&depositor, 1_500 * USDT_ONE).expect("second deposit");

    assert_eq!(env.token_balance(&env.revenue_wallet), 2_500 * USDT_ONE);
    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.cumulative_revenue, 2_500 * USDT_ONE);
}
