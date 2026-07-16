mod common;

use common::Env;
use solana_keypair::Keypair;
use solana_signer::Signer;
use trading::state::TradingConfig;

const USDT_ONE: u64 = 1_000_000;

#[test]
fn owner_can_drain_full_balance_and_reset_counters() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let payer = Keypair::new();
    env.ensure_split_atas();
    env.seed_buyback_budget(&payer);

    // seed_buyback_budget's own $400K exact-threshold deposit now fully
    // splits — ops/agent/buyback tranches all leave revenue_wallet
    // immediately, since buyback has its own real account too — so
    // revenue_wallet itself sits at 0 right after seed_buyback_budget. Add a
    // small below-threshold deposit so there's an actual unsplit balance in
    // revenue_wallet for this test to drain.
    let extra = Keypair::new();
    env.svm.airdrop(&extra.pubkey(), 10_000_000_000).unwrap();
    let usdt_mint = env.usdt_mint;
    let extra_usdt = env.create_ata(&usdt_mint, &extra.pubkey());
    env.mint_usdt(&extra_usdt, 1_000 * USDT_ONE);
    env.deposit_revenue(&extra, 1_000 * USDT_ONE).expect("top-up deposit");

    let before_config: TradingConfig = env.account(&env.trading_config);
    let buyback_wallet_before = env.token_balance(&env.buyback_wallet);
    assert!(buyback_wallet_before > 0);
    let vault_before = env.token_balance(&env.revenue_wallet);
    assert!(vault_before > 0);

    let destination = env.create_ata(&env.usdt_mint.clone(), &owner.pubkey());
    env.admin_drain_revenue(&owner, destination).expect("admin_drain_revenue");

    assert_eq!(env.token_balance(&env.revenue_wallet), 0);
    assert_eq!(env.token_balance(&destination), vault_before);
    // admin_drain_revenue only ever touches revenue_wallet — buyback_wallet
    // (a separate account/PDA) is untouched.
    assert_eq!(env.token_balance(&env.buyback_wallet), buyback_wallet_before);

    let after_config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(after_config.buyback_budget, 0);
    assert_eq!(after_config.cumulative_revenue, 0);
    assert_eq!(after_config.buyback_events, 0);
    assert_eq!(after_config.total_burned, before_config.total_burned);
}

#[test]
fn non_owner_cannot_drain_revenue() {
    let mut env = Env::new();
    let payer = Keypair::new();
    env.ensure_split_atas();
    env.seed_buyback_budget(&payer);

    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();
    let destination = env.create_ata(&env.usdt_mint.clone(), &attacker.pubkey());

    let result = env.admin_drain_revenue(&attacker, destination);
    common::assert_err(result, "Unauthorized");
}

#[test]
fn draining_an_empty_vault_is_rejected() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let destination = env.create_ata(&env.usdt_mint.clone(), &owner.pubkey());

    let result = env.admin_drain_revenue(&owner, destination);
    common::assert_err(result, "AmountZero");
}
