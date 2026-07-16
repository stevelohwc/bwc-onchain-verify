mod common;

use common::Env;
use solana_keypair::Keypair;
use solana_signer::Signer;
use trading::state::TradingConfig;

#[test]
fn owner_can_init_the_sale_pool_with_default_price() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();

    env.init_bwc_sale_pool(&owner).expect("init_bwc_sale_pool");

    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.bwc_sale_price_6dp, 1_000_000);
    assert_eq!(env.token_balance(&env.bwc_sale_pool_pda()), 0);
}

#[test]
fn second_init_call_fails() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    env.init_bwc_sale_pool(&owner).expect("first init");

    let result = env.init_bwc_sale_pool(&owner);
    assert!(result.is_err(), "second init_bwc_sale_pool call should fail (account already initialized)");
}

#[test]
fn non_owner_cannot_init_the_sale_pool() {
    let mut env = Env::new();
    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();

    let result = env.init_bwc_sale_pool(&attacker);
    common::assert_err(result, "Unauthorized");
}
