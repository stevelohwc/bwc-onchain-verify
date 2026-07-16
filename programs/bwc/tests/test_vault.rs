mod common;

use bwc::constants::*;
use common::*;
use solana_signer::Signer;

#[test]
fn lock_moves_tokens_into_vault() {
    let mut env = Env::new();
    env.give_seller_bwc(100 * BWC_ONE);

    let seller = env.seller.insecure_clone();
    let (bwc_mint, sb) = (env.bwc_mint, env.seller_bwc);
    env.lock(&seller, bwc_mint, sb, 60 * BWC_ONE).unwrap();

    let vault = env.vault_pda(&bwc_mint, &seller.pubkey());
    assert_eq!(env.token_balance(&vault), 60 * BWC_ONE);
    assert_eq!(env.token_balance(&env.seller_bwc), 40 * BWC_ONE);

    // top-up reuses the same vault
    env.lock(&seller, bwc_mint, sb, 10 * BWC_ONE).unwrap();
    assert_eq!(env.token_balance(&vault), 70 * BWC_ONE);
}

#[test]
fn lock_works_for_usdt_too() {
    let mut env = Env::new();
    let bu = env.buyer_usdt;
    env.mint_usdt(&bu, 500 * ONE);

    let buyer = env.buyer.insecure_clone();
    let usdt_mint = env.usdt_mint;
    env.lock(&buyer, usdt_mint, bu, 200 * ONE).unwrap();

    let vault = env.vault_pda(&usdt_mint, &buyer.pubkey());
    assert_eq!(env.token_balance(&vault), 200 * ONE);
}

#[test]
fn lock_rejects_foreign_mint() {
    let mut env = Env::new();
    // a random mint that is neither BWC nor USDT
    let payer = env.owner.insecure_clone();
    let foreign = litesvm_token::CreateMint::new(&mut env.svm, &payer)
        .decimals(6)
        .send()
        .unwrap();
    let buyer = env.buyer.insecure_clone();
    let ata = env.create_ata(&foreign, &buyer.pubkey());
    assert!(env.lock(&buyer, foreign, ata, ONE).is_err());
}

#[test]
fn unlock_returns_tokens_and_caps_at_balance() {
    let mut env = Env::new();
    env.give_seller_bwc(100 * BWC_ONE);
    let seller = env.seller.insecure_clone();
    let (bwc_mint, sb) = (env.bwc_mint, env.seller_bwc);
    env.lock(&seller, bwc_mint, sb, 100 * BWC_ONE).unwrap();

    env.unlock(&seller, bwc_mint, sb, 30 * BWC_ONE).unwrap();
    assert_eq!(env.token_balance(&env.seller_bwc), 30 * BWC_ONE);

    assert_err(
        env.unlock(&seller, bwc_mint, sb, 71 * BWC_ONE),
        "InsufficientLockedBalance",
    );
}

#[test]
fn lock_blocked_when_paused_but_unlock_allowed() {
    let mut env = Env::new();
    env.give_seller_bwc(10 * BWC_ONE);
    let seller = env.seller.insecure_clone();
    let (bwc_mint, sb) = (env.bwc_mint, env.seller_bwc);
    env.lock(&seller, bwc_mint, sb, 10 * BWC_ONE).unwrap();

    env.pause(true);
    assert_err(env.lock(&seller, bwc_mint, sb, BWC_ONE), "Paused");
    // exits always possible
    env.unlock(&seller, bwc_mint, sb, 10 * BWC_ONE).unwrap();
}
