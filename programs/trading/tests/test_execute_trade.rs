mod common;

use common::Env;
use solana_keypair::Keypair;
use solana_signer::Signer;

const USDT_ONE: u64 = 1_000_000;
const BWC_ONE: u64 = 100_000_000;

fn setup_locked_trade(env: &mut Env, seller: &Keypair, buyer: &Keypair, bwc_amount: u64, usdt_amount: u64) {
    for kp in [seller, buyer] {
        env.svm.airdrop(&kp.pubkey(), 10_000_000_000).unwrap();
    }
    let seller_bwc = env.create_ata(&env.bwc_mint.clone(), &seller.pubkey());
    env.mint_bwc(&seller_bwc, bwc_amount);
    env.lock(seller, env.bwc_mint, bwc_amount).expect("seller locks bwc");

    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer.pubkey());
    env.mint_usdt(&buyer_usdt, usdt_amount);
    env.lock(buyer, env.usdt_mint, usdt_amount).expect("buyer locks usdt");
}

#[test]
fn trade_swaps_locked_balances_and_burns_the_fee() {
    let mut env = Env::new();
    let seller = Keypair::new();
    let buyer = Keypair::new();
    setup_locked_trade(&mut env, &seller, &buyer, 100 * BWC_ONE, 100 * USDT_ONE);

    env.execute_trade(seller.pubkey(), buyer.pubkey(), 100 * BWC_ONE, 1_000_000).expect("trade");

    // 50 bps default trade fee (Task 2's DEFAULT_TRADE_FEE_BPS):
    // fee = fee_amount(100 * BWC_ONE, 50) = 500_000 base units (0.5 BWC),
    // so the buyer's wallet ATA ends up with 100 * BWC_ONE - 500_000. Proceeds
    // land straight in the buyer's own wallet, not a locked vault — see
    // execute_trade.rs's `buyer_bwc_ata` doc comment.
    let buyer_bwc_ata = env.buyer_bwc_ata(&buyer.pubkey());
    assert_eq!(env.token_balance(&buyer_bwc_ata), 9_950_000_000);

    // The seller's USDT proceeds land in their own wallet ATA too.
    let seller_usdt_ata = env.seller_usdt_ata(&seller.pubkey());
    assert_eq!(env.token_balance(&seller_usdt_ata), 100 * USDT_ONE);
}

#[test]
fn trade_settles_normally() {
    let mut env = Env::new();
    let seller = Keypair::new();
    let buyer = Keypair::new();
    setup_locked_trade(&mut env, &seller, &buyer, 10 * BWC_ONE, 10 * USDT_ONE);

    let result = env.execute_trade(seller.pubkey(), buyer.pubkey(), 10 * BWC_ONE, 1_000_000);
    result.expect("trade should succeed");
}

#[test]
fn matcher_only_can_execute_trades() {
    let mut env = Env::new();
    let seller = Keypair::new();
    let buyer = Keypair::new();
    setup_locked_trade(&mut env, &seller, &buyer, 10 * BWC_ONE, 10 * USDT_ONE);

    let not_matcher = Keypair::new();
    env.svm.airdrop(&not_matcher.pubkey(), 10_000_000_000).unwrap();
    let real_matcher = std::mem::replace(&mut env.matcher, not_matcher);
    let result = env.execute_trade(seller.pubkey(), buyer.pubkey(), 10 * BWC_ONE, 1_000_000);
    env.matcher = real_matcher;
    common::assert_err(result, "Unauthorized");
}
