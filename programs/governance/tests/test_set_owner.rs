mod common;

use common::{assert_err, Env};
use governance::state::GovernanceConfig;
use solana_keypair::Keypair;
use solana_signer::Signer;

#[test]
fn owner_can_transfer_ownership() {
    let mut env = Env::new();
    let new_owner = Keypair::new().pubkey();
    let owner = env.owner.insecure_clone();

    env.set_owner(&owner, new_owner).expect("set_owner failed");

    let config: GovernanceConfig = env.account(&env.governance_config);
    assert_eq!(config.owner, new_owner);
}

#[test]
fn non_owner_cannot_transfer_ownership() {
    let mut env = Env::new();
    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();
    let new_owner = Keypair::new().pubkey();

    let result = env.set_owner(&attacker, new_owner);

    assert_err(result, "Unauthorized");
}
