mod common;

use common::{assert_err, Env, ONE};
use solana_keypair::Keypair;
use solana_signer::Signer;

const BWC_ONE: u64 = 100_000_000;

#[test]
fn admin_drain_agent_dividend_empties_the_pool_to_destination() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();

    // Seed agent_dividend directly via a real split, matching how it's
    // actually funded in production (mint USDT, deposit, split).
    let payer = Keypair::new();
    env.svm.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();
    let payer_usdt = env.create_ata(&env.usdt_mint.clone(), &payer.pubkey());
    env.mint_usdt(&payer_usdt, 400_000 * ONE);
    env.deposit_revenue(&payer, payer_usdt, 400_000 * ONE).expect("deposit_revenue");

    let pool_before = env.token_balance(&env.agent_dividend);
    assert_eq!(pool_before, 80_000 * ONE); // 20% of $400K

    let destination = env.create_ata(&env.usdt_mint.clone(), &owner.pubkey());
    env.admin_drain_agent_dividend(&owner, destination).expect("admin_drain_agent_dividend");

    assert_eq!(env.token_balance(&env.agent_dividend), 0);
    assert_eq!(env.token_balance(&destination), pool_before);
}

#[test]
fn admin_drain_agent_dividend_rejects_non_owner() {
    let mut env = Env::new();
    let payer = Keypair::new();
    env.svm.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();
    let payer_usdt = env.create_ata(&env.usdt_mint.clone(), &payer.pubkey());
    env.mint_usdt(&payer_usdt, 400_000 * ONE);
    env.deposit_revenue(&payer, payer_usdt, 400_000 * ONE).expect("deposit_revenue");

    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();
    let destination = env.create_ata(&env.usdt_mint.clone(), &attacker.pubkey());

    let result = env.admin_drain_agent_dividend(&attacker, destination);
    assert_err(result, "Unauthorized");
}

#[test]
fn admin_drain_agent_dividend_rejects_when_empty() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let destination = env.create_ata(&env.usdt_mint.clone(), &owner.pubkey());

    let result = env.admin_drain_agent_dividend(&owner, destination);
    assert_err(result, "AmountZero");
}

#[test]
fn admin_drain_agent_dividend_rejects_wrong_mint_destination() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();

    let payer = Keypair::new();
    env.svm.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();
    let payer_usdt = env.create_ata(&env.usdt_mint.clone(), &payer.pubkey());
    env.mint_usdt(&payer_usdt, 400_000 * ONE);
    env.deposit_revenue(&payer, payer_usdt, 400_000 * ONE).expect("deposit_revenue");

    // Wrong mint: a BWC ATA instead of USDT — must be rejected before any
    // funds move, so a migration script that mixes up which treasury goes
    // with which call fails loudly instead of silently misrouting funds.
    let destination = env.create_ata(&env.bwc_mint.clone(), &owner.pubkey());
    let result = env.admin_drain_agent_dividend(&owner, destination);
    assert_err(result, "InvalidMint");
}

#[test]
fn admin_sweep_reward_vault_moves_an_agents_real_bwc_to_destination() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();

    // Register an agent and give them real BWC in their reward_vault,
    // matching how referral crediting actually funds it in production.
    // set_top_agent must run BEFORE register_agent: register_agent's upline
    // defaults to config.top_agent when None is passed, and self-upline is
    // only accepted when it already equals config.top_agent (see
    // agent_registry.rs's SelfUpline check) — so root registration needs
    // top_agent pointed at this agent first, not after.
    env.set_top_agent(&owner, env.agent).expect("set_top_agent");
    env.register_agent(&owner, env.agent, None).expect("register_agent");
    env.fund_reserve_direct(1_000 * BWC_ONE);
    let user = Keypair::new();
    env.svm.airdrop(&user.pubkey(), 10_000_000_000).unwrap();
    env.set_referral(&owner, user.pubkey(), env.agent).expect("set_referral");
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &user.pubkey());
    env.mint_usdt(&user_usdt, 1_000 * ONE);
    env.user_deposit_root(&user, user.pubkey(), env.agent, user_usdt, 1_000 * ONE)
        .expect("user_deposit_root");

    let reward_vault = env.reward_vault_pda(&env.agent);
    let staked_before = env.token_balance(&reward_vault);
    assert_eq!(staked_before, 100 * BWC_ONE); // 10% of $1000 deposit, root gets full split

    let destination = env.create_ata(&env.bwc_mint.clone(), &owner.pubkey());
    env.admin_sweep_reward_vault(&owner, env.agent, destination).expect("admin_sweep_reward_vault");

    assert_eq!(env.token_balance(&reward_vault), 0);
    assert_eq!(env.token_balance(&destination), staked_before);
}

#[test]
fn admin_sweep_reward_vault_rejects_non_owner() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    env.set_top_agent(&owner, env.agent).expect("set_top_agent");
    env.register_agent(&owner, env.agent, None).expect("register_agent");
    env.fund_reserve_direct(1_000 * BWC_ONE);
    let user = Keypair::new();
    env.svm.airdrop(&user.pubkey(), 10_000_000_000).unwrap();
    env.set_referral(&owner, user.pubkey(), env.agent).expect("set_referral");
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &user.pubkey());
    env.mint_usdt(&user_usdt, 1_000 * ONE);
    env.user_deposit_root(&user, user.pubkey(), env.agent, user_usdt, 1_000 * ONE)
        .expect("user_deposit_root");

    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();
    let destination = env.create_ata(&env.bwc_mint.clone(), &attacker.pubkey());

    let result = env.admin_sweep_reward_vault(&attacker, env.agent, destination);
    assert_err(result, "Unauthorized");
}

#[test]
fn admin_sweep_reward_vault_rejects_when_empty() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    env.register_agent(&owner, env.agent, None).expect("register_agent");

    let destination = env.create_ata(&env.bwc_mint.clone(), &owner.pubkey());
    let result = env.admin_sweep_reward_vault(&owner, env.agent, destination);
    assert_err(result, "AmountZero");
}

#[test]
fn admin_sweep_reward_vault_rejects_wrong_mint_destination() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    env.set_top_agent(&owner, env.agent).expect("set_top_agent");
    env.register_agent(&owner, env.agent, None).expect("register_agent");
    env.fund_reserve_direct(1_000 * BWC_ONE);
    let user = Keypair::new();
    env.svm.airdrop(&user.pubkey(), 10_000_000_000).unwrap();
    env.set_referral(&owner, user.pubkey(), env.agent).expect("set_referral");
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &user.pubkey());
    env.mint_usdt(&user_usdt, 1_000 * ONE);
    env.user_deposit_root(&user, user.pubkey(), env.agent, user_usdt, 1_000 * ONE)
        .expect("user_deposit_root");

    // Wrong mint: a USDT ATA instead of BWC.
    let destination = env.create_ata(&env.usdt_mint.clone(), &owner.pubkey());
    let result = env.admin_sweep_reward_vault(&owner, env.agent, destination);
    assert_err(result, "InvalidMint");
}
