mod common;

use common::Env;
use solana_keypair::Keypair;
use solana_signer::Signer;
use trading::state::TradingConfig;

const USDT_ONE: u64 = 1_000_000;
const BWC_ONE: u64 = 100_000_000;

/// Fund the Agent BWC Treasury's own ATA directly (test mint authority is `owner`).
fn fund_treasury(env: &mut Env, bwc_amount: u64) {
    env.ensure_agent_bwc_treasury_ata();
    let ata = env.agent_bwc_treasury_ata();
    env.mint_bwc(&ata, bwc_amount);
}

#[test]
fn redeem_commission_burns_treasury_and_pays_agent_at_one_dollar_peg() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let funder = Keypair::new();
    env.seed_buyback_budget(&funder);
    fund_treasury(&mut env, 1_000 * BWC_ONE);

    let config_before: TradingConfig = env.account(&env.trading_config);
    let buyback_wallet_before = env.token_balance(&env.buyback_wallet);
    let treasury_balance_before = env.token_balance(&env.agent_bwc_treasury_ata());

    let agent = Keypair::new().pubkey();
    env.redeem_commission(agent, 100 * BWC_ONE).expect("redeem_commission");

    // Treasury debited exactly the redeemed amount.
    assert_eq!(env.token_balance(&env.agent_bwc_treasury_ata()), treasury_balance_before - 100 * BWC_ONE);
    // Agent paid exactly the $1 peg cost, straight into their own wallet ATA
    // (not a locked vault) — created on the fly since they never had one.
    assert_eq!(env.token_balance(&env.agent_usdt_ata(&agent)), 100 * USDT_ONE);

    let config_after: TradingConfig = env.account(&env.trading_config);
    assert_eq!(env.token_balance(&env.buyback_wallet), buyback_wallet_before - 100 * USDT_ONE);
    assert_eq!(config_after.total_burned, config_before.total_burned + 100 * BWC_ONE);
}

#[test]
fn redeem_commission_pays_into_an_existing_agent_usdt_ata() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let funder = Keypair::new();
    env.seed_buyback_budget(&funder);
    fund_treasury(&mut env, 1_000 * BWC_ONE);

    let agent_kp = Keypair::new();
    env.svm.airdrop(&agent_kp.pubkey(), 10_000_000_000).unwrap();
    let usdt_mint = env.usdt_mint;
    env.create_ata(&usdt_mint, &agent_kp.pubkey()); // pre-existing, unlike the happy-path test
    env.mint_usdt(&env.agent_usdt_ata(&agent_kp.pubkey()), 5 * USDT_ONE); // agent already has some USDT

    env.redeem_commission(agent_kp.pubkey(), 100 * BWC_ONE).expect("redeem_commission");

    assert_eq!(env.token_balance(&env.agent_usdt_ata(&agent_kp.pubkey())), 5 * USDT_ONE + 100 * USDT_ONE);
}

#[test]
fn redeem_commission_over_budget_fails_with_no_state_change() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let funder = Keypair::new();
    env.seed_buyback_budget(&funder); // 280,000 USDT budget
    fund_treasury(&mut env, 1_000_000 * BWC_ONE);

    let config_before: TradingConfig = env.account(&env.trading_config);
    let buyback_wallet_before = env.token_balance(&env.buyback_wallet);
    let treasury_before = env.token_balance(&env.agent_bwc_treasury_ata());

    let agent = Keypair::new().pubkey();
    // 1,000,000 BWC at the $1 peg costs far more than the 280,000 USDT budget.
    let result = env.redeem_commission(agent, 1_000_000 * BWC_ONE);
    common::assert_err(result, "InsufficientBuybackBudget");

    // Rejected atomically: neither the burn nor the payout partially happened.
    let config_after: TradingConfig = env.account(&env.trading_config);
    assert_eq!(env.token_balance(&env.buyback_wallet), buyback_wallet_before);
    assert_eq!(config_after.total_burned, config_before.total_burned);
    assert_eq!(env.token_balance(&env.agent_bwc_treasury_ata()), treasury_before);
    assert_eq!(env.token_balance(&env.agent_usdt_ata(&agent)), 0);
}

#[test]
fn redeem_commission_insufficient_treasury_balance_fails() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let funder = Keypair::new();
    // seed_buyback_budget's user_deposit call also backs referral commission
    // on that $400K deposit into the treasury as a side effect, so the
    // treasury isn't empty afterward — read the real balance rather than
    // assuming a fixed starting amount, and ask for exactly one more than it
    // holds (its $1-peg cost is far under the 280,000 USDT budget seeded
    // above, so this can only trip the treasury-balance check, not the
    // budget one).
    env.seed_buyback_budget(&funder);
    let treasury_before = env.token_balance(&env.agent_bwc_treasury_ata());

    let agent = Keypair::new().pubkey();
    let result = env.redeem_commission(agent, treasury_before + 1);
    common::assert_err(result, "InsufficientTreasuryBalance");

    assert_eq!(env.token_balance(&env.agent_bwc_treasury_ata()), treasury_before);
    assert_eq!(env.token_balance(&env.agent_usdt_ata(&agent)), 0);
}

#[test]
fn redeem_commission_while_paused_fails() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let funder = Keypair::new();
    env.seed_buyback_budget(&funder);
    fund_treasury(&mut env, 1_000 * BWC_ONE);

    let owner = env.owner.insecure_clone();
    env.pause(true).expect("pause");

    let agent = Keypair::new().pubkey();
    let result = env.redeem_commission(agent, 10 * BWC_ONE);
    common::assert_err(result, "Paused");
    let _ = owner; // kept alive for clarity; pause() signs with env.owner internally
}

#[test]
fn redeem_commission_zero_amount_fails() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let funder = Keypair::new();
    env.seed_buyback_budget(&funder);
    fund_treasury(&mut env, 1_000 * BWC_ONE);

    let agent = Keypair::new().pubkey();
    let result = env.redeem_commission(agent, 0);
    common::assert_err(result, "AmountZero");
}

#[test]
fn only_the_treasury_keypair_can_redeem_commission() {
    let mut env = Env::new();
    env.ensure_split_atas();
    let funder = Keypair::new();
    env.seed_buyback_budget(&funder);
    fund_treasury(&mut env, 1_000 * BWC_ONE);

    let agent = Keypair::new().pubkey();
    let impostor = Keypair::new();
    env.svm.airdrop(&impostor.pubkey(), 10_000_000_000).unwrap();
    let real_treasury = std::mem::replace(&mut env.agent_bwc_treasury_keypair, impostor);
    let result = env.redeem_commission(agent, 10 * BWC_ONE);
    env.agent_bwc_treasury_keypair = real_treasury;

    // The impostor doesn't match trading_config.agent_bwc_treasury, so the
    // `treasury` account's `address = ...` constraint rejects it.
    common::assert_err(result, "ConstraintAddress");
}
