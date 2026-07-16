mod common;

use common::{assert_err, Env};
use governance::instructions::SetRevenueSplitArgs;
use governance::state::GovernanceConfig;
use solana_keypair::Keypair;
use solana_signer::Signer;

#[test]
fn owner_can_change_the_split_when_it_sums_to_ten_thousand() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();

    env.set_revenue_split(
        &owner,
        SetRevenueSplitArgs { buyback_bps: 6_000, agent_bps: 3_000, ops_bps: 1_000 },
    )
    .expect("set_revenue_split failed");

    let config: GovernanceConfig = env.account(&env.governance_config);
    assert_eq!(config.buyback_bps, 6_000);
    assert_eq!(config.agent_bps, 3_000);
    assert_eq!(config.ops_bps, 1_000);
}

#[test]
fn split_must_sum_to_exactly_ten_thousand() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();

    let result = env.set_revenue_split(
        &owner,
        SetRevenueSplitArgs { buyback_bps: 6_000, agent_bps: 3_000, ops_bps: 500 },
    );

    assert_err(result, "InvalidSplitBps");
}

#[test]
fn split_rejects_over_ten_thousand() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let result = env.set_revenue_split(
        &owner,
        SetRevenueSplitArgs { buyback_bps: 6_000, agent_bps: 3_000, ops_bps: 2_000 },
    );
    assert_err(result, "InvalidSplitBps");
}

#[test]
fn non_owner_cannot_change_the_split() {
    let mut env = Env::new();
    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();

    let result = env.set_revenue_split(
        &attacker,
        SetRevenueSplitArgs { buyback_bps: 7_000, agent_bps: 2_000, ops_bps: 1_000 },
    );

    assert_err(result, "Unauthorized");
}
