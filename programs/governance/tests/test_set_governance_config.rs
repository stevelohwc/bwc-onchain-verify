mod common;

use common::{assert_err, Env};
use governance::instructions::SetGovernanceConfigArgs;
use governance::state::GovernanceConfig;
use solana_keypair::Keypair;
use solana_signer::Signer;

#[test]
fn owner_can_update_matcher_top_agent_and_paused() {
    let mut env = Env::new();
    let new_matcher = Keypair::new().pubkey();
    let new_top_agent = Keypair::new().pubkey();
    let owner = env.owner.insecure_clone();

    env.set_governance_config(
        &owner,
        SetGovernanceConfigArgs {
            matcher: Some(new_matcher),
            top_agent: Some(new_top_agent),
            paused: Some(true),
            trading_program: None,
        },
    )
    .expect("set_governance_config failed");

    let config: GovernanceConfig = env.account(&env.governance_config);
    assert_eq!(config.matcher, new_matcher);
    assert_eq!(config.top_agent, new_top_agent);
    assert!(config.paused);
}

#[test]
fn unset_fields_are_left_unchanged() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let original: GovernanceConfig = env.account(&env.governance_config);

    env.set_governance_config(
        &owner,
        SetGovernanceConfigArgs {
            matcher: None,
            top_agent: None,
            paused: Some(true),
            trading_program: None,
        },
    )
    .expect("set_governance_config failed");

    let config: GovernanceConfig = env.account(&env.governance_config);
    assert_eq!(config.matcher, original.matcher);
    assert_eq!(config.top_agent, original.top_agent);
    assert!(config.paused);
}

#[test]
fn non_owner_cannot_update_config() {
    let mut env = Env::new();
    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();

    let result = env.set_governance_config(
        &attacker,
        SetGovernanceConfigArgs {
            matcher: None,
            top_agent: None,
            paused: Some(true),
            trading_program: None,
        },
    );

    assert_err(result, "Unauthorized");
}

#[test]
fn owner_can_set_trading_program() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let trading_program = Keypair::new().pubkey();

    env.set_governance_config(
        &owner,
        SetGovernanceConfigArgs {
            matcher: None,
            top_agent: None,
            paused: None,
            trading_program: Some(trading_program),
        },
    )
    .expect("set_governance_config failed");

    let config: GovernanceConfig = env.account(&env.governance_config);
    assert_eq!(config.trading_program, trading_program);
}
