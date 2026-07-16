mod common;

use common::Env;
use solana_keypair::Keypair;
use solana_signer::Signer;

#[test]
fn init_commission_bwc_pool_creates_an_empty_pool() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();

    env.init_commission_bwc_pool(&owner).expect("init_commission_bwc_pool");

    assert_eq!(env.token_balance(&env.commission_bwc_pool_pda()), 0);
}

#[test]
fn init_commission_bwc_pool_rejects_non_owner() {
    let mut env = Env::new();
    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();

    let result = env.init_commission_bwc_pool(&attacker);
    common::assert_err(result, "Unauthorized");
}

#[test]
fn init_commission_bwc_pool_rejects_a_second_call() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    env.init_commission_bwc_pool(&owner).expect("first init_commission_bwc_pool");

    let result = env.init_commission_bwc_pool(&owner);
    assert!(result.is_err(), "second init_commission_bwc_pool call must fail (account already in use)");
}
