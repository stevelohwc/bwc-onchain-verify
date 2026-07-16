mod common;

use anchor_lang::{InstructionData, ToAccountMetas};
use common::Env;
use solana_keypair::Keypair;
use solana_signer::Signer;
use trading::constants::{BUYBACK_THRESHOLD, MAX_AUTO_SPLITS};
use trading::state::TradingConfig;

const USDT_ONE: u64 = 1_000_000;

fn setup_with_purchase(env: &mut Env, usdt_amount: u64) {
    env.ensure_split_atas();
    env.ensure_agent_bwc_treasury_ata();
    env.ensure_fund_wallet_ata();
    let owner = env.owner.insecure_clone();
    env.init_commission_bwc_pool(&owner).expect("init_commission_bwc_pool");
    env.fund_commission_bwc_pool_direct(1_000_000 * 100_000_000);

    let user = Keypair::new();
    env.svm.airdrop(&user.pubkey(), 10_000_000_000).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &user.pubkey());
    env.mint_usdt(&user_usdt, usdt_amount);
    env.user_deposit(&user, usdt_amount).expect("deposit");
}

#[test]
fn release_sweeps_fund_treasury_into_revenue_treasury() {
    let mut env = Env::new();
    setup_with_purchase(&mut env, 1_000 * USDT_ONE);
    let owner = env.owner.insecure_clone();

    assert_eq!(env.token_balance(&env.fund_wallet_ata()), 1_000 * USDT_ONE);
    env.admin_release_fund_treasury(&owner).expect("admin_release_fund_treasury");

    assert_eq!(env.token_balance(&env.fund_wallet_ata()), 0);
    assert_eq!(env.token_balance(&env.revenue_wallet), 1_000 * USDT_ONE);
    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.cumulative_revenue, 1_000 * USDT_ONE);
}

#[test]
fn release_below_threshold_does_not_auto_split() {
    let mut env = Env::new();
    setup_with_purchase(&mut env, 1_000 * USDT_ONE);
    let owner = env.owner.insecure_clone();

    env.admin_release_fund_treasury(&owner).expect("admin_release_fund_treasury");

    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.buyback_events, 0);
    assert_eq!(env.token_balance(&env.buyback_wallet), 0);
}

#[test]
fn release_crossing_400k_auto_splits_using_governed_ratio() {
    let mut env = Env::new();
    setup_with_purchase(&mut env, 400_000 * USDT_ONE);
    let owner = env.owner.insecure_clone();

    env.admin_release_fund_treasury(&owner).expect("admin_release_fund_treasury");

    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.buyback_events, 1);
    // Default governed split is 70/20/10 — the buyback tranche physically
    // leaves to its own buyback_wallet account, same as ops/agents.
    assert_eq!(env.token_balance(&env.buyback_wallet), 280_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.ops_usdt_ata()), 40_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.commission_usdt_ata()), 80_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.revenue_wallet), 0);
}

#[test]
fn release_caps_at_max_auto_splits_and_carries_remainder() {
    // MAX_AUTO_SPLITS (5) caps the auto-split loop per admin_release_fund_treasury
    // call — one tranche's worth of USDT beyond the cap must be left sitting
    // unsplit in revenue_wallet, not lost, ready for the next release call to
    // pick up.
    let tranches = MAX_AUTO_SPLITS as u64 + 1; // one more than the cap allows in one call
    let deposit_amount = tranches * BUYBACK_THRESHOLD;

    let mut env = Env::new();
    setup_with_purchase(&mut env, deposit_amount);
    let owner = env.owner.insecure_clone();

    env.admin_release_fund_treasury(&owner).expect("admin_release_fund_treasury");

    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.buyback_events, MAX_AUTO_SPLITS as u32); // capped, not tranches
    // Default governed split is 70/20/10 — each $400K tranche moves $280K
    // into buyback_wallet.
    assert_eq!(env.token_balance(&env.buyback_wallet), MAX_AUTO_SPLITS as u64 * 280_000 * USDT_ONE);
    // The whole deposit is recognized as revenue regardless of how many
    // splits actually ran.
    assert_eq!(config.cumulative_revenue, deposit_amount);
    assert_eq!(env.token_balance(&env.ops_usdt_ata()), MAX_AUTO_SPLITS as u64 * 40_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.commission_usdt_ata()), MAX_AUTO_SPLITS as u64 * 80_000 * USDT_ONE);

    // The 6th tranche's worth of USDT is genuinely sitting unsplit in
    // revenue_wallet — not lost. The buyback tranche no longer stays inside
    // revenue_wallet, so its own balance IS the unsplit residual directly.
    let unsplit = env.token_balance(&env.revenue_wallet);
    assert_eq!(unsplit, BUYBACK_THRESHOLD);

    // The very next release call (even with fund_wallet empty) can't pick up
    // the remainder itself — that unsplit amount already lives in
    // revenue_wallet, so it takes a fresh deposit's worth of fund_wallet
    // activity flowing through another release to push revenue_wallet over
    // threshold again and trigger exactly one more split.
    let user2 = Keypair::new();
    env.svm.airdrop(&user2.pubkey(), 10_000_000_000).unwrap();
    let user2_usdt = env.create_ata(&env.usdt_mint.clone(), &user2.pubkey());
    env.mint_usdt(&user2_usdt, 10 * USDT_ONE);
    env.user_deposit(&user2, 10 * USDT_ONE).expect("small top-up deposit");
    env.admin_release_fund_treasury(&owner).expect("second admin_release_fund_treasury");

    let config2: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config2.buyback_events, MAX_AUTO_SPLITS as u32 + 1);
}

#[test]
fn release_rejects_wrong_fund_wallet_authority() {
    // Fund Treasury is a real externally-owned wallet now, not a program
    // PDA — prove the instruction can't be tricked into "releasing" an
    // unrelated wallet's balance as if it were Fund Treasury's by swapping
    // in a fresh, unrelated keypair (and its own funded USDT ATA) in place
    // of the real fund_wallet_authority/fund_wallet_ata pair. Built by hand
    // (not via env.admin_release_fund_treasury(), which always uses the
    // real env.fund_wallet) — mirrors test_buy_bwc.rs's
    // buy_bwc_rejects_wrong_agent_bwc_treasury_ata pattern.
    let mut env = Env::new();
    setup_with_purchase(&mut env, 1_000 * USDT_ONE);
    let owner = env.owner.insecure_clone();

    let fake_fund_wallet = Keypair::new();
    env.svm.airdrop(&fake_fund_wallet.pubkey(), 10_000_000_000).unwrap();
    let fake_fund_wallet_ata = env.create_ata(&env.usdt_mint.clone(), &fake_fund_wallet.pubkey());
    env.mint_usdt(&fake_fund_wallet_ata, 1_000 * USDT_ONE);

    let accounts = trading::accounts::AdminReleaseFundTreasury {
        owner: owner.pubkey(),
        governance_config: env.governance_config,
        trading_config: env.trading_config,
        fund_wallet_authority: fake_fund_wallet.pubkey(),
        fund_wallet_ata: fake_fund_wallet_ata,
        revenue_wallet: env.revenue_wallet,
        buyback_wallet: env.buyback_wallet,
        ops_usdt: env.ops_usdt_ata(),
        commission_usdt: env.commission_usdt_ata(),
        token_program: litesvm_token::TOKEN_ID,
    }
    .to_account_metas(None);
    let ix = anchor_lang::solana_program::instruction::Instruction {
        program_id: trading::id(),
        accounts,
        data: trading::instruction::AdminReleaseFundTreasury {}.data(),
    };
    let owner_kp = owner.insecure_clone();
    let fake_kp = fake_fund_wallet.insecure_clone();
    let result = env.send(&[ix], &owner_kp, &[&fake_kp]);
    common::assert_err(result, "Unauthorized");
}

#[test]
fn release_rejects_non_owner() {
    let mut env = Env::new();
    setup_with_purchase(&mut env, 1_000 * USDT_ONE);
    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();

    let result = env.admin_release_fund_treasury(&attacker);
    common::assert_err(result, "Unauthorized");
}

#[test]
fn release_rejects_when_fund_treasury_is_empty() {
    let mut env = Env::new();
    env.ensure_split_atas();
    env.ensure_fund_wallet_ata();
    let owner = env.owner.insecure_clone();

    let result = env.admin_release_fund_treasury(&owner);
    common::assert_err(result, "AmountZero");
}

#[test]
fn release_accumulates_across_multiple_purchases_before_release() {
    let mut env = Env::new();
    setup_with_purchase(&mut env, 300_000 * USDT_ONE);
    let owner = env.owner.insecure_clone();

    let user2 = Keypair::new();
    env.svm.airdrop(&user2.pubkey(), 10_000_000_000).unwrap();
    let user2_usdt = env.create_ata(&env.usdt_mint.clone(), &user2.pubkey());
    env.mint_usdt(&user2_usdt, 300_000 * USDT_ONE);
    env.user_deposit(&user2, 300_000 * USDT_ONE).expect("second deposit");

    // Both purchases' USDT sat in fund_wallet, untouched, across two separate
    // user_deposit calls — one release now sees the combined $600K and splits once.
    assert_eq!(env.token_balance(&env.fund_wallet_ata()), 600_000 * USDT_ONE);
    env.admin_release_fund_treasury(&owner).expect("admin_release_fund_treasury");

    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.buyback_events, 1);
    assert_eq!(config.cumulative_revenue, 600_000 * USDT_ONE);
}
