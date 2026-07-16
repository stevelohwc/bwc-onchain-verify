mod common;

use bwc::constants::*;
use bwc::state::*;
use common::*;
use solana_signer::Signer;

#[test]
fn deposit_auto_splits_when_crossing_threshold() {
    let mut env = Env::new();
    let amount = BUYBACK_THRESHOLD; // $400,000 — one full cycle
    let bu = env.buyer_usdt;
    env.mint_usdt(&bu, amount);
    let buyer = env.buyer.insecure_clone();

    // No manual split_revenue call — the deposit itself must split.
    env.deposit_revenue(&buyer, bu, amount).unwrap();

    assert_eq!(env.token_balance(&env.agent_dividend), 80_000 * ONE); // 20%
    assert_eq!(env.token_balance(&env.ops_usdt), 40_000 * ONE); // 10%
    assert_eq!(env.token_balance(&env.revenue_vault), 280_000 * ONE); // 70% stays, earmarked
    let config: Config = env.account(&env.config);
    assert_eq!(config.buyback_budget, 280_000 * ONE);
    assert_eq!(config.buyback_events, 1);
    assert_eq!(config.cumulative_revenue, amount);
}

#[test]
fn deposit_below_threshold_does_not_split() {
    let mut env = Env::new();
    let bu = env.buyer_usdt;
    env.mint_usdt(&bu, 399_999 * ONE);
    let buyer = env.buyer.insecure_clone();
    env.deposit_revenue(&buyer, bu, 399_999 * ONE).unwrap();

    let config: Config = env.account(&env.config);
    assert_eq!(config.buyback_budget, 0);
    assert_eq!(config.buyback_events, 0);
    assert_eq!(env.token_balance(&env.agent_dividend), 0);
    assert_eq!(env.token_balance(&env.revenue_vault), 399_999 * ONE);
}

#[test]
fn deposit_auto_splits_multiple_tranches_capped() {
    let mut env = Env::new();
    let amount = BUYBACK_THRESHOLD * 11; // 11 tranches; only MAX_AUTO_SPLITS (5) split
    let bu = env.buyer_usdt;
    env.mint_usdt(&bu, amount);
    let buyer = env.buyer.insecure_clone();
    env.deposit_revenue(&buyer, bu, amount).unwrap();

    let config: Config = env.account(&env.config);
    assert_eq!(config.buyback_events, MAX_AUTO_SPLITS as u32);
    assert_eq!(config.buyback_budget, 280_000 * ONE * 5);
    assert_eq!(env.token_balance(&env.agent_dividend), 80_000 * ONE * 5);
    assert_eq!(env.token_balance(&env.ops_usdt), 40_000 * ONE * 5);
    // remaining unsplit = vault − budget = six full $400K tranches
    let vault = env.token_balance(&env.revenue_vault);
    assert_eq!(vault - config.buyback_budget, BUYBACK_THRESHOLD * 6);
}

#[test]
fn deposit_and_split_70_20_10_exactly() {
    let mut env = Env::new();
    let amount = BUYBACK_THRESHOLD; // $400,000 revenue per cycle
    let bu = env.buyer_usdt;
    env.mint_usdt(&bu, amount);

    let buyer = env.buyer.insecure_clone();
    // deposit auto-splits when it crosses the threshold
    env.deposit_revenue(&buyer, bu, amount).unwrap();
    let config: Config = env.account(&env.config);
    assert_eq!(config.cumulative_revenue, amount);

    assert_eq!(env.token_balance(&env.agent_dividend), 80_000 * ONE); // 20%
    assert_eq!(env.token_balance(&env.ops_usdt), 40_000 * ONE); // 10%
    assert_eq!(env.token_balance(&env.revenue_vault), 280_000 * ONE); // 70% buyback tranche

    let config: Config = env.account(&env.config);
    assert_eq!(config.buyback_budget, 280_000 * ONE);
    assert_eq!(config.buyback_events, 1);
}

#[test]
fn split_rejects_more_than_unsplit_vault_balance() {
    let mut env = Env::new();
    let bu = env.buyer_usdt;
    env.mint_usdt(&bu, 100 * ONE);
    let buyer = env.buyer.insecure_clone();
    env.deposit_revenue(&buyer, bu, 100 * ONE).unwrap();

    let matcher = env.matcher.insecure_clone();
    assert_err(env.split_revenue(&matcher, 101 * ONE), "InsufficientBudget");
}

#[test]
fn split_requires_matcher_or_owner() {
    let mut env = Env::new();
    let bu = env.buyer_usdt;
    env.mint_usdt(&bu, 100 * ONE);
    let buyer = env.buyer.insecure_clone();
    env.deposit_revenue(&buyer, bu, 100 * ONE).unwrap();
    assert_err(env.split_revenue(&buyer, 100 * ONE), "Unauthorized");

    // owner is allowed
    let owner = env.owner.insecure_clone();
    env.split_revenue(&owner, 100 * ONE).unwrap();
}

#[test]
fn buyback_burn_shrinks_supply_and_raises_price() {
    let mut env = Env::new();
    // Seller locks 300,000 BWC for sale at well below the NTA floor.
    // With only 300K BWC minted, NTA = $20M / 300K = $66.67 — so $1.00 is safe.
    env.give_seller_bwc(300_000 * BWC_ONE);
    let seller = env.seller.insecure_clone();
    let (bwc_mint, sb) = (env.bwc_mint, env.seller_bwc);
    env.lock(&seller, bwc_mint, sb, 300_000 * BWC_ONE).unwrap();

    // $400K revenue arrives; deposit auto-splits: 70% = $280K buyback budget.
    let bu = env.buyer_usdt;
    env.mint_usdt(&bu, BUYBACK_THRESHOLD);
    let buyer = env.buyer.insecure_clone();
    env.deposit_revenue(&buyer, bu, BUYBACK_THRESHOLD).unwrap();
    let matcher = env.matcher.insecure_clone();

    let supply_before = env.bwc_supply(); // 300_000 * BWC_ONE
    // At $1.00: costs (280_000 * BWC_ONE * 1_000_000) / BWC_ONE = 280_000_000_000 = 280_000 * ONE USDT
    let burn_amount = 280_000 * BWC_ONE;
    let sk = env.seller.pubkey();
    env.buyback_burn(&matcher, sk, burn_amount, 1_000_000)
        .unwrap();

    // Supply shrank by burn_amount (8dp BWC base units).
    // Post-burn supply = 300_000 * BWC_ONE - 280_000 * BWC_ONE = 20_000 * BWC_ONE
    assert_eq!(env.bwc_supply(), supply_before - burn_amount);
    assert_eq!(
        env.token_balance(&env.vault_pda(&env.usdt_mint, &sk)),
        280_000 * ONE // seller received 280K USDT
    );
    let config: Config = env.account(&env.config);
    assert_eq!(config.buyback_budget, 0);
    assert_eq!(config.total_burned, burn_amount);

    // Burn price rose sharply: $20M backing / 20K BWC supply = $1,000/BWC.
    // Formula: (20_000_000 * 1_000_000 * BWC_ONE) / (20_000 * BWC_ONE) = 20_000_000_000 / 20 = 1_000_000_000
    assert_eq!(burn_price_6dp(env.bwc_supply()), 1_000_000_000);

    // Unsold remainder stays locked (300K - 280K = 20K BWC).
    assert_eq!(
        env.token_balance(&env.vault_pda(&env.bwc_mint, &sk)),
        20_000 * BWC_ONE
    );
}

#[test]
fn buyback_cannot_exceed_budget() {
    let mut env = Env::new();
    env.give_seller_bwc(1_000 * BWC_ONE);
    let seller = env.seller.insecure_clone();
    let (bwc_mint, sb) = (env.bwc_mint, env.seller_bwc);
    env.lock(&seller, bwc_mint, sb, 1_000 * BWC_ONE).unwrap();

    let bu = env.buyer_usdt;
    env.mint_usdt(&bu, 100 * ONE);
    let buyer = env.buyer.insecure_clone();
    env.deposit_revenue(&buyer, bu, 100 * ONE).unwrap();
    let matcher = env.matcher.insecure_clone();
    env.split_revenue(&matcher, 100 * ONE).unwrap(); // budget = 70 USDT

    let sk = env.seller.pubkey();
    // 71 BWC at $1.00 costs 71 USDT > budget of 70 USDT → must fail.
    assert_err(
        env.buyback_burn(&matcher, sk, 71 * BWC_ONE, 1_000_000),
        "InsufficientBuybackBudget",
    );
}

#[test]
fn buyback_rejects_price_above_nta() {
    let mut env = Env::new();
    env.give_seller_bwc(1_000 * BWC_ONE);
    let seller = env.seller.insecure_clone();
    let (bwc_mint, sb) = (env.bwc_mint, env.seller_bwc);
    env.lock(&seller, bwc_mint, sb, 1_000 * BWC_ONE).unwrap();

    // Generous budget so only the price-vs-NTA guard can reject this burn.
    let bu = env.buyer_usdt;
    env.mint_usdt(&bu, BUYBACK_THRESHOLD);
    let buyer = env.buyer.insecure_clone();
    env.deposit_revenue(&buyer, bu, BUYBACK_THRESHOLD).unwrap();
    let matcher = env.matcher.insecure_clone();

    // Live NTA = backing / supply. With 1_000 BWC minted: $20M / 1K = $20,000/BWC.
    // One micro-unit above it must revert — the protocol never pays above NTA.
    let nta = burn_price_6dp(env.bwc_supply());
    let sk = env.seller.pubkey();
    assert_err(
        env.buyback_burn(&matcher, sk, 10 * BWC_ONE, nta + 1),
        "PriceAboveNta",
    );
}

#[test]
fn buyback_requires_matcher_or_owner() {
    let mut env = Env::new();
    env.give_seller_bwc(10 * BWC_ONE);
    let seller = env.seller.insecure_clone();
    let (bwc_mint, sb) = (env.bwc_mint, env.seller_bwc);
    env.lock(&seller, bwc_mint, sb, 10 * BWC_ONE).unwrap();

    let attacker = env.buyer.insecure_clone();
    let sk = env.seller.pubkey();
    assert_err(
        env.buyback_burn(&attacker, sk, BWC_ONE, ONE),
        "Unauthorized",
    );
}

#[test]
fn split_with_no_agents_carries_dividend() {
    use bwc::state::Config;
    let mut env = Env::new();
    // Deposit one full $400K tranche; no agents registered yet.
    let payer = env.owner.insecure_clone();
    let payer_usdt = env.create_ata(&env.usdt_mint.clone(), &payer.pubkey());
    env.mint_usdt(&payer_usdt, 400_000 * ONE);
    env.deposit_revenue(&payer, payer_usdt, 400_000 * ONE).unwrap();

    let cfg: Config = env.account(&env.config);
    // 20% of 400K = 80K USDT, held in the dividend vault and carried.
    assert_eq!(env.token_balance(&env.agent_dividend), 80_000 * ONE);
    assert_eq!(cfg.dividend_carry, 80_000 * ONE);
    assert_eq!(cfg.acc_usdt_per_bwc, 0); // nothing to weight against yet
    assert_eq!(cfg.buyback_budget, 280_000 * ONE); // 70%
    assert_eq!(env.token_balance(&env.ops_usdt), 40_000 * ONE); // 10%
}

#[test]
fn set_config_validates_fee_and_authority() {
    let mut env = Env::new();
    let args = bwc::instructions::SetConfigArgs {
        matcher: None,
        ops_wallet: None,
        agent_wallet: None,
        trade_fee_bps: Some(10_001),
        cancel_fee_bps: None,
        paused: None,
        top_agent: None,
    };
    let owner = env.owner.insecure_clone();
    assert_err(env.set_config(&owner, args), "FeeTooHigh");

    let args = bwc::instructions::SetConfigArgs {
        matcher: None,
        ops_wallet: None,
        agent_wallet: None,
        trade_fee_bps: Some(100),
        cancel_fee_bps: None,
        paused: None,
        top_agent: None,
    };
    let matcher = env.matcher.insecure_clone();
    assert_err(env.set_config(&matcher, args.clone()), "Unauthorized");
    env.set_config(&owner, args).unwrap();
    let config: Config = env.account(&env.config);
    assert_eq!(config.trade_fee_bps, 100);
}
