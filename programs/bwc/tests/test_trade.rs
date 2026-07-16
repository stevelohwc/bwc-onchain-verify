mod common;

use bwc::constants::*;
use bwc::state::*;
use common::*;
use solana_signer::Signer;

/// seller locks 100 BWC; buyer locks 210 USDT
fn setup_vaults(env: &mut Env) {
    env.give_seller_bwc(100 * BWC_ONE);
    let bu = env.buyer_usdt;
    env.mint_usdt(&bu, 210 * ONE);

    let seller = env.seller.insecure_clone();
    let (bwc_mint, sb) = (env.bwc_mint, env.seller_bwc);
    env.lock(&seller, bwc_mint, sb, 100 * BWC_ONE).unwrap();
    let buyer = env.buyer.insecure_clone();
    let usdt_mint = env.usdt_mint;
    env.lock(&buyer, usdt_mint, bu, 210 * ONE).unwrap();
}

#[test]
fn trade_settles_between_vaults_at_platform_price() {
    let mut env = Env::new();
    setup_vaults(&mut env);
    let supply_before = env.bwc_supply();

    let matcher = env.matcher.insecure_clone();
    let (sk, bk) = (env.seller.pubkey(), env.buyer.pubkey());
    env.execute_trade(&matcher, sk, bk, 100 * BWC_ONE, 1_050_000)
        .unwrap();

    let cost = usdt_cost(100 * BWC_ONE, 1_050_000); // 105 USDT (6dp)
    let fee = fee_amount(100 * BWC_ONE, DEFAULT_TRADE_FEE_BPS); // 0.5 BWC (8dp)

    // proceeds stay locked in the counterparty vaults
    assert_eq!(
        env.token_balance(&env.vault_pda(&env.usdt_mint, &sk)),
        cost
    );
    assert_eq!(
        env.token_balance(&env.vault_pda(&env.bwc_mint, &bk)),
        100 * BWC_ONE - fee
    );
    assert_eq!(
        env.token_balance(&env.vault_pda(&env.usdt_mint, &bk)),
        210 * ONE - cost
    );
    assert_eq!(env.token_balance(&env.vault_pda(&env.bwc_mint, &sk)), 0);
    assert_eq!(env.bwc_supply(), supply_before - fee);

    let config: Config = env.account(&env.config);
    assert_eq!(config.total_burned, fee);

    // buyer can withdraw the purchase
    let buyer = env.buyer.insecure_clone();
    let (bwc_mint, bb) = (env.bwc_mint, env.buyer_bwc);
    env.unlock(&buyer, bwc_mint, bb, 100 * BWC_ONE - fee)
        .unwrap();
    assert_eq!(env.token_balance(&env.buyer_bwc), 100 * BWC_ONE - fee);
}

#[test]
fn non_matcher_cannot_settle() {
    let mut env = Env::new();
    setup_vaults(&mut env);
    let attacker = env.buyer.insecure_clone();
    let (sk, bk) = (env.seller.pubkey(), env.buyer.pubkey());
    assert_err(
        env.execute_trade(&attacker, sk, bk, BWC_ONE, ONE),
        "Unauthorized",
    );
}

#[test]
fn trade_cannot_exceed_locked_balances() {
    let mut env = Env::new();
    setup_vaults(&mut env);
    let matcher = env.matcher.insecure_clone();
    let (sk, bk) = (env.seller.pubkey(), env.buyer.pubkey());

    // more BWC than the seller locked
    assert_err(
        env.execute_trade(&matcher, sk, bk, 101 * BWC_ONE, ONE),
        "InsufficientLockedBalance",
    );
    // cost above the buyer's locked USDT (100 BWC @ $3 = $300 > $210)
    assert_err(
        env.execute_trade(&matcher, sk, bk, 100 * BWC_ONE, 3_000_000),
        "InsufficientLockedBalance",
    );
}

#[test]
fn self_trade_rejected() {
    let mut env = Env::new();
    setup_vaults(&mut env);
    // give the seller a USDT vault too, so both PDA lookups succeed and the
    // explicit SelfTrade guard is what rejects the settlement
    let su = env.seller_usdt;
    env.mint_usdt(&su, 10 * ONE);
    let seller = env.seller.insecure_clone();
    let usdt_mint = env.usdt_mint;
    env.lock(&seller, usdt_mint, su, 10 * ONE).unwrap();

    let matcher = env.matcher.insecure_clone();
    let sk = env.seller.pubkey();
    // anchor's duplicate-mutable-account check rejects the aliased vaults
    // before the handler's SelfTrade guard can even run
    assert_err(
        env.execute_trade(&matcher, sk, sk, BWC_ONE, ONE),
        "ConstraintDuplicateMutableAccount",
    );
}

#[test]
fn partial_fills_leave_remainder_locked() {
    let mut env = Env::new();
    setup_vaults(&mut env);
    let matcher = env.matcher.insecure_clone();
    let (sk, bk) = (env.seller.pubkey(), env.buyer.pubkey());

    env.execute_trade(&matcher, sk, bk, 40 * BWC_ONE, ONE)
        .unwrap();
    assert_eq!(
        env.token_balance(&env.vault_pda(&env.bwc_mint, &sk)),
        60 * BWC_ONE
    );
    env.execute_trade(&matcher, sk, bk, 60 * BWC_ONE, ONE)
        .unwrap();
    assert_eq!(env.token_balance(&env.vault_pda(&env.bwc_mint, &sk)), 0);
}

#[test]
fn trade_blocked_when_paused() {
    let mut env = Env::new();
    setup_vaults(&mut env);
    env.pause(true);
    let matcher = env.matcher.insecure_clone();
    let (sk, bk) = (env.seller.pubkey(), env.buyer.pubkey());
    assert_err(
        env.execute_trade(&matcher, sk, bk, BWC_ONE, ONE),
        "Paused",
    );
}
