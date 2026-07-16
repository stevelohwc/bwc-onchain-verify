mod common;

use bwc::constants::*;
use bwc::state::{Agent, Config};
use common::*;
use litesvm_token::spl_token::instruction::AuthorityType;
use litesvm_token::SetAuthority;
use solana_keypair::Keypair;
use solana_signer::Signer;

/// Reassign the test bwc_mint's authority from `owner` to the Config PDA —
/// mirrors the real devnet deployment (see test_mint_agent_reserve.rs's
/// identical helper). `buy_bwc` mints straight to the buyer, so it only
/// works when this holds.
fn hand_mint_authority_to_config(env: &mut Env) {
    let owner = env.owner.insecure_clone();
    let bwc_mint = env.bwc_mint;
    let config = env.config;
    SetAuthority::new(&mut env.svm, &owner, &bwc_mint, AuthorityType::MintTokens)
        .new_authority(&config)
        .send()
        .expect("reassigning mint authority failed");
}

/// Register closer (under upline) and upline (root), fund reserve, set referral.
/// Returns (buyer_kp, closer, upline).
fn setup_two_level(env: &mut Env) -> (Keypair, solana_pubkey::Pubkey, solana_pubkey::Pubkey) {
    let owner = env.owner.insecure_clone();
    let upline = Keypair::new().pubkey();
    let closer = Keypair::new().pubkey();
    let buyer_kp = Keypair::new();
    let buyer = buyer_kp.pubkey();
    env.register_agent(&owner, upline, None).unwrap();
    env.register_agent(&owner, closer, Some(upline)).unwrap();
    env.set_referral(&owner, buyer, closer).unwrap();
    env.fund_reserve_direct(1_000 * BWC_ONE);
    (buyer_kp, closer, upline)
}

#[test]
fn buy_bwc_mints_at_one_dollar_peg_and_credits_referral() {
    let mut env = Env::new();
    let (buyer_kp, closer, upline) = setup_two_level(&mut env);
    hand_mint_authority_to_config(&mut env);
    let buyer = buyer_kp.pubkey();

    env.svm.airdrop(&buyer, 1_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer);
    env.mint_usdt(&buyer_usdt, 100 * ONE);
    let buyer_bwc = env.create_ata(&env.bwc_mint.clone(), &buyer);

    env.buy_bwc(&buyer_kp, buyer, closer, upline, buyer_usdt, buyer_bwc, 100 * ONE).unwrap();

    // $100 at the $1 peg -> 100 BWC minted straight to the buyer.
    assert_eq!(env.token_balance(&buyer_bwc), 100 * BWC_ONE);
    // buyer's USDT left their wallet and became protocol revenue.
    assert_eq!(env.token_balance(&buyer_usdt), 0);
    let cfg: Config = env.account(&env.config);
    assert_eq!(cfg.cumulative_revenue, 100 * ONE);

    // referral still fires exactly like user_deposit: 7% closer, 3% upline.
    assert_eq!(env.token_balance(&env.reward_vault_pda(&closer)), 7 * BWC_ONE);
    assert_eq!(env.token_balance(&env.reward_vault_pda(&upline)), 3 * BWC_ONE);
}

#[test]
fn buy_bwc_root_closer_gets_full_10pct_referral() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let root = env.owner.pubkey();
    env.register_agent(&owner, root, Some(root)).unwrap();
    let buyer_kp = Keypair::new();
    let buyer = buyer_kp.pubkey();
    env.set_referral(&owner, buyer, root).unwrap();
    env.fund_reserve_direct(1_000 * BWC_ONE);
    hand_mint_authority_to_config(&mut env);

    env.svm.airdrop(&buyer, 1_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer);
    env.mint_usdt(&buyer_usdt, 100 * ONE);
    let buyer_bwc = env.create_ata(&env.bwc_mint.clone(), &buyer);

    env.buy_bwc_root(&buyer_kp, buyer, root, buyer_usdt, buyer_bwc, 100 * ONE).unwrap();

    assert_eq!(env.token_balance(&buyer_bwc), 100 * BWC_ONE);
    assert_eq!(env.token_balance(&env.reward_vault_pda(&root)), 10 * BWC_ONE);
    let a: Agent = env.account(&env.agent_pda(&root));
    assert_eq!(a.bwc_stake, 10 * BWC_ONE);
}

#[test]
fn buy_bwc_rejects_zero_amount() {
    let mut env = Env::new();
    let (buyer_kp, closer, upline) = setup_two_level(&mut env);
    hand_mint_authority_to_config(&mut env);
    let buyer = buyer_kp.pubkey();
    env.svm.airdrop(&buyer, 1_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer);
    let buyer_bwc = env.create_ata(&env.bwc_mint.clone(), &buyer);

    let res = env.buy_bwc(&buyer_kp, buyer, closer, upline, buyer_usdt, buyer_bwc, 0);
    assert_err(res, "AmountZero");
}

#[test]
fn buy_bwc_requires_a_referral() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let closer = Keypair::new().pubkey();
    env.register_agent(&owner, closer, None).unwrap();
    env.fund_reserve_direct(1_000 * BWC_ONE);
    hand_mint_authority_to_config(&mut env);

    // buyer never got a referral set for them.
    let buyer_kp = Keypair::new();
    let buyer = buyer_kp.pubkey();
    env.svm.airdrop(&buyer, 1_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer);
    env.mint_usdt(&buyer_usdt, 100 * ONE);
    let buyer_bwc = env.create_ata(&env.bwc_mint.clone(), &buyer);

    let res = env.buy_bwc(&buyer_kp, buyer, closer, closer, buyer_usdt, buyer_bwc, 100 * ONE);
    assert!(res.is_err());
}

#[test]
fn buy_bwc_fails_when_reserve_short() {
    let mut env = Env::new();
    let (buyer_kp, closer, upline) = setup_two_level(&mut env);
    hand_mint_authority_to_config(&mut env);
    let buyer = buyer_kp.pubkey();
    env.svm.airdrop(&buyer, 1_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer);
    env.mint_usdt(&buyer_usdt, 20_000 * ONE);
    let buyer_bwc = env.create_ata(&env.bwc_mint.clone(), &buyer);

    // 10% referral on a 20,000 USDT purchase = 2,000 BWC, more than the
    // 1,000 BWC reserve funded in setup_two_level.
    let res = env.buy_bwc(&buyer_kp, buyer, closer, upline, buyer_usdt, buyer_bwc, 20_000 * ONE);
    assert_err(res, "InsufficientReserve");
}
