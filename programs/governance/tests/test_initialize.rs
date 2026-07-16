mod common;

use common::Env;
use governance::state::{CommissionSchedule, GovernanceConfig};
use solana_signer::Signer;

#[test]
fn initialize_sets_owner_matcher_top_agent_and_default_split() {
    let env = Env::new();

    let config: GovernanceConfig = env.account(&env.governance_config);
    assert_eq!(config.owner, env.owner.pubkey());
    assert_eq!(config.matcher, env.matcher.pubkey());
    assert_eq!(config.top_agent, env.owner.pubkey()); // defaults to payer
    assert!(!config.paused);
    assert_eq!(config.buyback_bps, 7_000);
    assert_eq!(config.agent_bps, 2_000);
    assert_eq!(config.ops_bps, 1_000);
}

#[test]
fn initialize_sets_the_live_commission_schedule() {
    let env = Env::new();

    let schedule: CommissionSchedule = env.account(&env.commission_schedule);
    assert_eq!(schedule.bps, vec![700, 300]);
}
