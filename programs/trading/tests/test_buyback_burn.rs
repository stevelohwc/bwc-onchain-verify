mod common;

use common::Env;
use solana_keypair::Keypair;
use solana_signer::Signer;
use trading::state::TradingConfig;

const USDT_ONE: u64 = 1_000_000;
const BWC_ONE: u64 = 100_000_000;

#[test]
fn buyback_burn_pays_from_budget_and_burns_seller_bwc() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let funder = Keypair::new();
    env.seed_buyback_budget(&funder);

    assert_eq!(env.token_balance(&env.buyback_wallet), 280_000 * USDT_ONE);

    let seller = Keypair::new();
    env.svm.airdrop(&seller.pubkey(), 10_000_000_000).unwrap();
    let seller_bwc = env.create_ata(&env.bwc_mint.clone(), &seller.pubkey());
    env.mint_bwc(&seller_bwc, 100 * BWC_ONE);
    env.lock(&seller, env.bwc_mint, 100 * BWC_ONE).expect("lock");

    env.buyback_burn(seller.pubkey(), 100 * BWC_ONE, 1_000_000).expect("buyback_burn");

    let config_after: TradingConfig = env.account(&env.trading_config);
    assert_eq!(env.token_balance(&env.buyback_wallet), 280_000 * USDT_ONE - 100 * USDT_ONE);
    assert_eq!(config_after.total_burned, 100 * BWC_ONE);

    // proceeds land directly in the seller's own wallet ATA, not a locked
    // vault — a buyback match is a guaranteed exit, no `unlock` step needed.
    let seller_usdt_ata = env.seller_usdt_ata(&seller.pubkey());
    assert_eq!(env.token_balance(&seller_usdt_ata), 100 * USDT_ONE);
}

#[test]
fn buyback_burn_pays_into_an_existing_seller_usdt_ata() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let funder = Keypair::new();
    env.seed_buyback_budget(&funder);

    let seller = Keypair::new();
    env.svm.airdrop(&seller.pubkey(), 10_000_000_000).unwrap();
    let seller_bwc = env.create_ata(&env.bwc_mint.clone(), &seller.pubkey());
    env.mint_bwc(&seller_bwc, 100 * BWC_ONE);
    env.lock(&seller, env.bwc_mint, 100 * BWC_ONE).expect("lock");
    let usdt_mint = env.usdt_mint;
    env.create_ata(&usdt_mint, &seller.pubkey()); // pre-existing, unlike the happy-path test
    env.mint_usdt(&env.seller_usdt_ata(&seller.pubkey()), 5 * USDT_ONE); // seller already has some USDT

    env.buyback_burn(seller.pubkey(), 100 * BWC_ONE, 1_000_000).expect("buyback_burn");

    assert_eq!(env.token_balance(&env.seller_usdt_ata(&seller.pubkey())), 5 * USDT_ONE + 100 * USDT_ONE);
}

#[test]
fn buyback_burn_over_budget_fails() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let funder = Keypair::new();
    env.seed_buyback_budget(&funder);

    let seller = Keypair::new();
    env.svm.airdrop(&seller.pubkey(), 10_000_000_000).unwrap();
    let seller_bwc = env.create_ata(&env.bwc_mint.clone(), &seller.pubkey());
    env.mint_bwc(&seller_bwc, 1_000_000 * BWC_ONE);
    env.lock(&seller, env.bwc_mint, 1_000_000 * BWC_ONE).expect("lock");

    let result = env.buyback_burn(seller.pubkey(), 1_000_000 * BWC_ONE, 1_000_000);
    common::assert_err(result, "InsufficientBuybackBudget");
}

#[test]
fn buyback_burn_above_nta_price_succeeds() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let funder = Keypair::new();
    env.seed_buyback_budget(&funder);

    // Pad supply up toward the ~20,000,000 BWC genesis baseline so live NTA
    // settles near $1 — the buyback used to reject any burn priced above
    // this, but it should now buy at any price as long as the budget allows.
    let padding = Keypair::new();
    env.svm.airdrop(&padding.pubkey(), 10_000_000_000).unwrap();
    let padding_bwc = env.create_ata(&env.bwc_mint.clone(), &padding.pubkey());
    env.mint_bwc(&padding_bwc, 19_000_000 * BWC_ONE);

    let seller = Keypair::new();
    env.svm.airdrop(&seller.pubkey(), 10_000_000_000).unwrap();
    let seller_bwc = env.create_ata(&env.bwc_mint.clone(), &seller.pubkey());
    env.mint_bwc(&seller_bwc, 100 * BWC_ONE);
    env.lock(&seller, env.bwc_mint, 100 * BWC_ONE).expect("lock");

    let mint: anchor_spl::token::Mint = env.account(&env.bwc_mint);
    let nta = trading::constants::burn_price_6dp(mint.supply);
    assert!(nta < 2_000_000, "test setup should keep NTA below the $2 test price, got {nta}");

    // $2/BWC is well above the ~$1 NTA computed above, but the buyback has no
    // price ceiling anymore — only the budget check (see
    // buyback_burn_over_budget_fails) constrains it.
    env.buyback_burn(seller.pubkey(), 100 * BWC_ONE, 2_000_000).expect("buyback_burn");

    let config_after: TradingConfig = env.account(&env.trading_config);
    assert_eq!(env.token_balance(&env.buyback_wallet), 280_000 * USDT_ONE - 200 * USDT_ONE);
    assert_eq!(config_after.total_burned, 100 * BWC_ONE);
}

#[test]
fn matcher_only_can_buyback_burn() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let funder = Keypair::new();
    env.seed_buyback_budget(&funder);

    let seller = Keypair::new();
    env.svm.airdrop(&seller.pubkey(), 10_000_000_000).unwrap();
    let seller_bwc = env.create_ata(&env.bwc_mint.clone(), &seller.pubkey());
    env.mint_bwc(&seller_bwc, 10 * BWC_ONE);
    env.lock(&seller, env.bwc_mint, 10 * BWC_ONE).expect("lock");

    let not_matcher = Keypair::new();
    env.svm.airdrop(&not_matcher.pubkey(), 10_000_000_000).unwrap();
    let real_matcher = std::mem::replace(&mut env.matcher, not_matcher);
    let result = env.buyback_burn(seller.pubkey(), 10 * BWC_ONE, 1_000_000);
    env.matcher = real_matcher;
    common::assert_err(result, "Unauthorized");
}
