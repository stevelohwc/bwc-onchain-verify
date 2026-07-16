mod common;

use bwc::constants::*;
use bwc::state::*;
use common::*;
use solana_keypair::Keypair;
use solana_signer::Signer;

#[test]
fn owner_can_drain_full_balance_and_reset_counters() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let amount = BUYBACK_THRESHOLD;
    let bu = env.buyer_usdt;
    env.mint_usdt(&bu, amount);
    let buyer = env.buyer.insecure_clone();
    env.deposit_revenue(&buyer, bu, amount).unwrap();

    let before_config: Config = env.account(&env.config);
    assert!(before_config.buyback_budget > 0);
    let vault_before = env.token_balance(&env.revenue_vault);
    assert!(vault_before > 0);
    let dividend_before = env.token_balance(&env.agent_dividend);

    let destination = env.create_ata(&env.usdt_mint.clone(), &owner.pubkey());
    env.admin_drain_revenue(&owner, destination).expect("admin_drain_revenue");

    assert_eq!(env.token_balance(&env.revenue_vault), 0);
    assert_eq!(env.token_balance(&destination), vault_before);
    // The separate agent_dividend vault is untouched by this instruction.
    assert_eq!(env.token_balance(&env.agent_dividend), dividend_before);

    let after_config: Config = env.account(&env.config);
    assert_eq!(after_config.buyback_budget, 0);
    assert_eq!(after_config.cumulative_revenue, 0);
    assert_eq!(after_config.buyback_events, 0);
    assert_eq!(after_config.total_burned, before_config.total_burned);
    assert_eq!(after_config.dividend_carry, before_config.dividend_carry);
    assert_eq!(after_config.acc_usdt_per_bwc, before_config.acc_usdt_per_bwc);
}

#[test]
fn non_owner_cannot_drain_revenue() {
    let mut env = Env::new();
    let amount = BUYBACK_THRESHOLD;
    let bu = env.buyer_usdt;
    env.mint_usdt(&bu, amount);
    let buyer = env.buyer.insecure_clone();
    env.deposit_revenue(&buyer, bu, amount).unwrap();

    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();
    let destination = env.create_ata(&env.usdt_mint.clone(), &attacker.pubkey());

    let result = env.admin_drain_revenue(&attacker, destination);
    common::assert_err(result, "Unauthorized");
}

#[test]
fn draining_an_empty_vault_is_rejected() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let destination = env.create_ata(&env.usdt_mint.clone(), &owner.pubkey());

    let result = env.admin_drain_revenue(&owner, destination);
    common::assert_err(result, "AmountZero");
}
