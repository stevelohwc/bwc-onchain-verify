mod common;

use bwc::constants::*;
use bwc::state::{Agent, Config, Referral};
use common::*;
use solana_keypair::Keypair;
use solana_signer::Signer;

#[test]
fn register_agent_defaults_upline_to_top_agent() {
    let mut env = Env::new();
    let a = Keypair::new().pubkey();
    env.register_agent(&env.owner.insecure_clone(), a, None).unwrap();
    let agent: Agent = env.account(&env.agent_pda(&a));
    assert_eq!(agent.authority, a);
    assert_eq!(agent.upline, env.owner.pubkey()); // top_agent defaulted to owner
    assert!(agent.active);
    assert_eq!(agent.bwc_stake, 0);
}

#[test]
fn register_agent_rejects_self_upline_for_non_root() {
    let mut env = Env::new();
    let a = Keypair::new().pubkey();
    let res = env.register_agent(&env.owner.insecure_clone(), a, Some(a));
    assert_err(res, "SelfUpline");
}

#[test]
fn set_referral_records_closer() {
    let mut env = Env::new();
    let closer = Keypair::new().pubkey();
    env.register_agent(&env.owner.insecure_clone(), closer, None).unwrap();
    let user = Keypair::new().pubkey();
    env.set_referral(&env.matcher.insecure_clone(), user, closer).unwrap();
    let r: Referral = env.account(&env.referral_pda(&user));
    assert_eq!(r.user, user);
    assert_eq!(r.closer, closer);
}

#[test]
fn set_top_agent_via_set_config() {
    let mut env = Env::new();
    let new_top = Keypair::new().pubkey();
    env.set_top_agent(&env.owner.insecure_clone(), new_top).unwrap();
    let cfg: Config = env.account(&env.config);
    assert_eq!(cfg.top_agent, new_top);
}

#[test]
fn fund_reserve_moves_bwc_in() {
    let mut env = Env::new();
    let funder = env.owner.insecure_clone();
    let funder_bwc = env.create_ata(&env.bwc_mint.clone(), &funder.pubkey());
    env.mint_bwc(&funder_bwc, 1_000 * BWC_ONE);
    env.fund_reserve(&funder, funder_bwc, 400 * BWC_ONE).unwrap();
    assert_eq!(env.token_balance(&env.agent_reserve), 400 * BWC_ONE);
}

/// Register closer (under upline) and upline (root), fund reserve, set referral.
/// The depositing wallet is the referral's `user`, so it signs `user_deposit`.
/// Returns (user_kp, closer, upline).
fn setup_two_level(env: &mut Env) -> (Keypair, solana_pubkey::Pubkey, solana_pubkey::Pubkey) {
    let owner = env.owner.insecure_clone();
    let upline = Keypair::new().pubkey();
    let closer = Keypair::new().pubkey();
    let user_kp = Keypair::new();
    let user = user_kp.pubkey();
    // upline is registered under the top agent (owner); closer is registered under upline
    env.register_agent(&owner, upline, None).unwrap();
    env.register_agent(&owner, closer, Some(upline)).unwrap();
    env.set_referral(&owner, user, closer).unwrap();
    env.fund_reserve_direct(1_000 * BWC_ONE);
    (user_kp, closer, upline)
}

#[test]
fn user_deposit_credits_closer_7pct_and_upline_3pct() {
    let mut env = Env::new();
    let (user_kp, closer, upline) = setup_two_level(&mut env);
    let user = user_kp.pubkey();

    // the user wallet signs its own deposit
    env.svm.airdrop(&user_kp.pubkey(), 1_000_000_000).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &user_kp.pubkey());
    env.mint_usdt(&user_usdt, 1_000 * ONE);

    env.user_deposit(&user_kp, user, closer, upline, user_usdt, 1_000 * ONE).unwrap();

    // 7% = 70 BWC to closer vault, 3% = 30 BWC to upline vault
    assert_eq!(env.token_balance(&env.reward_vault_pda(&closer)), 70 * BWC_ONE);
    assert_eq!(env.token_balance(&env.reward_vault_pda(&upline)), 30 * BWC_ONE);

    let ca: Agent = env.account(&env.agent_pda(&closer));
    let ua: Agent = env.account(&env.agent_pda(&upline));
    assert_eq!(ca.bwc_stake, 70 * BWC_ONE);
    assert_eq!(ua.bwc_stake, 30 * BWC_ONE);
    let cfg: Config = env.account(&env.config);
    assert_eq!(cfg.total_agent_bwc, 100 * BWC_ONE);
    assert_eq!(cfg.cumulative_revenue, 1_000 * ONE);
    let _ = user;
}

#[test]
fn user_deposit_root_closer_gets_full_10pct() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    // closer IS the root (top agent = owner); its upline == itself.
    let root = env.owner.pubkey();
    env.register_agent(&owner, root, Some(root)).unwrap(); // root self-upline allowed
    let user_kp = Keypair::new();
    let user = user_kp.pubkey();
    env.set_referral(&owner, user, root).unwrap();
    env.fund_reserve_direct(1_000 * BWC_ONE);

    env.svm.airdrop(&user_kp.pubkey(), 1_000_000_000).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &user_kp.pubkey());
    env.mint_usdt(&user_usdt, 1_000 * ONE);

    // root is both closer and upline -> pass None for the upline accounts
    env.user_deposit_root(&user_kp, user, root, user_usdt, 1_000 * ONE).unwrap();

    // full 10% = 100 BWC credited to the root vault
    assert_eq!(env.token_balance(&env.reward_vault_pda(&root)), 100 * BWC_ONE);
    let a: Agent = env.account(&env.agent_pda(&root));
    assert_eq!(a.bwc_stake, 100 * BWC_ONE);
}

#[test]
fn user_deposit_fails_when_reserve_short() {
    let mut env = Env::new();
    let (user_kp, closer, upline) = setup_two_level(&mut env);
    let user = user_kp.pubkey();
    // drain not funded enough: re-init env reserve is 1000 BWC from setup; deposit
    // needs only 100, so instead test a large deposit that needs 200 BWC but reserve
    // holds 1000 -> still ok. Use a fresh tiny reserve scenario:
    env.svm.airdrop(&user_kp.pubkey(), 1_000_000_000).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &user_kp.pubkey());
    env.mint_usdt(&user_usdt, 20_000 * ONE);
    // 10% of 20_000 = 2_000 BWC needed, reserve only has 1_000 BWC -> InsufficientReserve
    let res = env.user_deposit(&user_kp, user, closer, upline, user_usdt, 20_000 * ONE);
    assert_err(res, "InsufficientReserve");
}

#[test]
fn dividend_accrues_pro_rata_and_claims() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    // The root must be a registered agent to receive the 3% upline credits.
    env.register_agent(&owner, env.owner.pubkey(), Some(env.owner.pubkey())).unwrap();
    env.fund_reserve_direct(10_000 * BWC_ONE);

    // Two sibling agents under the root. Keep their Keypairs so they can sign claims.
    let a_kp = Keypair::new();
    let b_kp = Keypair::new();
    let (a, b) = (a_kp.pubkey(), b_kp.pubkey());
    for k in [&a, &b] {
        env.svm.airdrop(k, 1_000_000_000).unwrap();
    }
    env.register_agent(&owner, a, None).unwrap(); // upline defaults to root
    env.register_agent(&owner, b, None).unwrap();

    // Each agent closes one user depositing 1000 USDT -> each gets 70 BWC stake
    // (and the root upline gets 30 BWC each time).
    for closer in [a, b] {
        // The depositing wallet is itself the referral's `user` (the on-chain
        // `referral` PDA is seeded by the signer), so it signs its own deposit.
        let ud = Keypair::new();
        let user = ud.pubkey();
        env.svm.airdrop(&user, 1_000_000_000).unwrap();
        env.set_referral(&owner, user, closer).unwrap();
        let user_usdt = env.create_ata(&env.usdt_mint.clone(), &user);
        env.mint_usdt(&user_usdt, 1_000 * ONE);
        env.user_deposit(&ud, user, closer, env.owner.pubkey(), user_usdt, 1_000 * ONE)
            .unwrap();
    }
    // Stakes now: a = 70, b = 70, root = 60 BWC. total_agent_bwc = 200 BWC.

    // Drive a $400K split -> 20% = 80K USDT dividend accrues by BWC weight.
    let payer_usdt = env.create_ata(&env.usdt_mint.clone(), &owner.pubkey());
    env.mint_usdt(&payer_usdt, 400_000 * ONE);
    env.deposit_revenue(&owner, payer_usdt, 400_000 * ONE).unwrap();

    env.claim_dividend(&a_kp).unwrap();
    env.claim_dividend(&b_kp).unwrap();
    let a_paid = env.token_balance(&env.agent_usdt_ata(&a));
    let b_paid = env.token_balance(&env.agent_usdt_ata(&b));
    // 70/200 of 80K = 28K each (equal stake -> equal, exact share).
    assert_eq!(a_paid, 28_000 * ONE);
    assert_eq!(b_paid, 28_000 * ONE);
}

#[test]
fn sell_back_burns_bwc_pays_one_dollar_from_buyback_budget() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let a_kp = Keypair::new();
    let a = a_kp.pubkey();
    env.svm.airdrop(&a, 1_000_000_000).unwrap();
    env.register_agent(&owner, a, None).unwrap();
    env.register_agent(&owner, env.owner.pubkey(), Some(env.owner.pubkey())).unwrap();
    env.fund_reserve_direct(10_000 * BWC_ONE);

    // Give `a` a 70 BWC stake via a 1000 USDT referral deposit (a is closer).
    let ud = Keypair::new();
    env.svm.airdrop(&ud.pubkey(), 1_000_000_000).unwrap();
    let user = ud.pubkey();
    env.set_referral(&owner, user, a).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &ud.pubkey());
    env.mint_usdt(&user_usdt, 1_000 * ONE);
    env.user_deposit(&ud, user, a, env.owner.pubkey(), user_usdt, 1_000 * ONE).unwrap();
    assert_eq!(env.token_balance(&env.reward_vault_pda(&a)), 70 * BWC_ONE);

    // Build a buyback budget by depositing one $400K tranche (70% -> 280K budget).
    let payer = env.owner.insecure_clone();
    let payer_usdt = env.create_ata(&env.usdt_mint.clone(), &payer.pubkey());
    env.mint_usdt(&payer_usdt, 400_000 * ONE);
    env.deposit_revenue(&payer, payer_usdt, 400_000 * ONE).unwrap();

    let supply_before = env.bwc_supply();
    env.sell_back(&a_kp, 70 * BWC_ONE).unwrap();

    // 70 BWC burned, supply down 70, agent paid exactly $70.
    assert_eq!(env.bwc_supply(), supply_before - 70 * BWC_ONE);
    assert_eq!(env.token_balance(&env.reward_vault_pda(&a)), 0);
    assert_eq!(env.token_balance(&env.agent_usdt_ata(&a)), 70 * ONE);
    let agent: Agent = env.account(&env.agent_pda(&a));
    assert_eq!(agent.bwc_stake, 0);
    assert_eq!(agent.lifetime_soldback_bwc, 70 * BWC_ONE);
}

#[test]
fn sell_back_rejects_more_than_stake() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let a_kp = Keypair::new();
    let a = a_kp.pubkey();
    env.svm.airdrop(&a, 1_000_000_000).unwrap();
    env.register_agent(&owner, a, None).unwrap();
    let res = env.sell_back(&a_kp, 1 * BWC_ONE); // zero stake
    assert_err(res, "InsufficientStake");
}

// ---------------------------------------------------------------------------
// Task 10 — end-to-end pipeline + final hardening pass.
//
// The on-chain `referral` PDA is seeded by the depositing SIGNER (`user.key()`),
// so in every scenario the depositing wallet IS the referral's `user`: we call
// `set_referral(&owner, ud.pubkey(), closer)` and sign `user_deposit` with `ud`.
// ---------------------------------------------------------------------------

#[test]
fn end_to_end_deposit_to_burn_pipeline() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let upline_kp = Keypair::new();
    let closer_kp = Keypair::new();
    let upline = upline_kp.pubkey();
    let closer = closer_kp.pubkey();
    for k in [&upline, &closer] {
        env.svm.airdrop(k, 1_000_000_000).unwrap();
    }
    env.register_agent(&owner, upline, None).unwrap();           // under root
    env.register_agent(&owner, closer, Some(upline)).unwrap();   // under upline
    env.fund_reserve_direct(10_000 * BWC_ONE);

    // 1. user deposit 1000 USDT -> closer +70, upline +30 BWC.
    // The depositing wallet IS the referral's `user` (PDA seeded by the signer).
    let ud = Keypair::new();
    env.svm.airdrop(&ud.pubkey(), 1_000_000_000).unwrap();
    let user = ud.pubkey();
    env.set_referral(&owner, user, closer).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &ud.pubkey());
    env.mint_usdt(&user_usdt, 1_000 * ONE);
    env.user_deposit(&ud, user, closer, upline, user_usdt, 1_000 * ONE).unwrap();
    assert_eq!(env.token_balance(&env.reward_vault_pda(&closer)), 70 * BWC_ONE);

    // 2. revenue crosses $400K -> dividend accrues by BWC weight
    let payer_usdt = env.create_ata(&env.usdt_mint.clone(), &owner.pubkey());
    env.mint_usdt(&payer_usdt, 400_000 * ONE);
    env.deposit_revenue(&owner, payer_usdt, 400_000 * ONE).unwrap();

    // 3. closer claims its dividend (70/100 weight) and 4. sells back at $1, burned
    env.claim_dividend(&closer_kp).unwrap();
    assert_eq!(env.token_balance(&env.agent_usdt_ata(&closer)), 56_000 * ONE);

    let supply_before = env.bwc_supply();
    env.sell_back(&closer_kp, 70 * BWC_ONE).unwrap();
    assert_eq!(env.bwc_supply(), supply_before - 70 * BWC_ONE);

    let cfg: bwc::state::Config = env.account(&env.config);
    assert_eq!(cfg.total_burned, 70 * BWC_ONE);
    assert_eq!(cfg.total_agent_bwc, 30 * BWC_ONE); // only the upline's stake remains
    assert_eq!(env.token_balance(&env.reward_vault_pda(&upline)), 30 * BWC_ONE);
}

/// Hardening 1: the zero-agents carry is parked, then later folded into the
/// accumulator on the next split once there is staked BWC to weight it by.
#[test]
fn dividend_carry_then_consumed() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let root = env.owner.pubkey();
    env.register_agent(&owner, root, Some(root)).unwrap(); // root self-upline

    // $400K with no staked agents -> 20% (80K) parks in `dividend_carry`,
    // the accumulator is untouched, and the USDT sits in the dividend pool.
    let payer_usdt = env.create_ata(&env.usdt_mint.clone(), &owner.pubkey());
    env.mint_usdt(&payer_usdt, 400_000 * ONE);
    env.deposit_revenue(&owner, payer_usdt, 400_000 * ONE).unwrap();
    let cfg: Config = env.account(&env.config);
    assert_eq!(cfg.dividend_carry, 80_000 * ONE);
    assert_eq!(cfg.acc_usdt_per_bwc, 0);
    assert_eq!(env.token_balance(&env.agent_dividend), 80_000 * ONE);

    // Now create a stake: agent A under root closes a 1000 USDT deposit.
    env.fund_reserve_direct(1_000 * BWC_ONE);
    let a_kp = Keypair::new();
    let a = a_kp.pubkey();
    env.svm.airdrop(&a, 1_000_000_000).unwrap();
    env.register_agent(&owner, a, None).unwrap(); // upline defaults to root

    let ud = Keypair::new();
    env.svm.airdrop(&ud.pubkey(), 1_000_000_000).unwrap();
    let user = ud.pubkey();
    env.set_referral(&owner, user, a).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &ud.pubkey());
    env.mint_usdt(&user_usdt, 1_000 * ONE);
    env.user_deposit(&ud, user, a, root, user_usdt, 1_000 * ONE).unwrap();
    // A +70, root +30 -> total_agent_bwc = 100 BWC.
    let cfg: Config = env.account(&env.config);
    assert_eq!(cfg.total_agent_bwc, 100 * BWC_ONE);

    // Second $400K: now total_agent_bwc > 0, so dist = 80K(new) + 80K(carry) = 160K
    // folds into the accumulator and the carry is cleared.
    let payer_usdt2 = env.create_ata(&env.usdt_mint.clone(), &a);
    env.mint_usdt(&payer_usdt2, 400_000 * ONE);
    env.deposit_revenue(&a_kp, payer_usdt2, 400_000 * ONE).unwrap();
    let cfg: Config = env.account(&env.config);
    assert_eq!(cfg.dividend_carry, 0);

    // A claims its 70/100 slice of the full 160K distribution = 112K USDT.
    env.claim_dividend(&a_kp).unwrap();
    assert_eq!(env.token_balance(&env.agent_usdt_ata(&a)), 112_000 * ONE);
}

/// Hardening 2: the root (closer == upline) branch of the reserve check.
#[test]
fn user_deposit_root_fails_when_reserve_short() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let root = env.owner.pubkey();
    env.register_agent(&owner, root, Some(root)).unwrap();

    let ud = Keypair::new();
    env.svm.airdrop(&ud.pubkey(), 1_000_000_000).unwrap();
    let user = ud.pubkey();
    env.set_referral(&owner, user, root).unwrap();
    // A 1000 USDT deposit needs 100 BWC at 10%; the reserve only holds 50.
    env.fund_reserve_direct(50 * BWC_ONE);
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &ud.pubkey());
    env.mint_usdt(&user_usdt, 1_000 * ONE);

    let res = env.user_deposit_root(&ud, user, root, user_usdt, 1_000 * ONE);
    assert_err(res, "InsufficientReserve");
}

/// Hardening 3: a single deposit that both auto-splits AND credits referral BWC.
/// The split runs BEFORE the deposit's own referral stake is credited, so at
/// split time `total_agent_bwc == 0` and the 20% tranche is carried — the
/// deposit's own BWC does not earn from the split it triggered.
#[test]
fn user_deposit_crossing_threshold_splits_and_credits() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let root = env.owner.pubkey();
    env.register_agent(&owner, root, Some(root)).unwrap();

    let a_kp = Keypair::new();
    let a = a_kp.pubkey();
    env.svm.airdrop(&a, 1_000_000_000).unwrap();
    env.register_agent(&owner, a, None).unwrap(); // upline defaults to root
    env.fund_reserve_direct(40_000 * BWC_ONE);

    let ud = Keypair::new();
    env.svm.airdrop(&ud.pubkey(), 1_000_000_000).unwrap();
    let user = ud.pubkey();
    env.set_referral(&owner, user, a).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &ud.pubkey());
    env.mint_usdt(&user_usdt, 400_000 * ONE);

    // ONE deposit that crosses the $400K threshold.
    env.user_deposit(&ud, user, a, root, user_usdt, 400_000 * ONE).unwrap();

    let aa: Agent = env.account(&env.agent_pda(&a));
    let cfg: Config = env.account(&env.config);
    assert_eq!(aa.bwc_stake, 28_000 * BWC_ONE);       // 7% of 400K at $1 peg
    assert_eq!(cfg.buyback_budget, 280_000 * ONE);    // 70% of the split
    assert_eq!(cfg.dividend_carry, 80_000 * ONE);     // 20% carried (no stake at split time)
    let root_agent: Agent = env.account(&env.agent_pda(&env.owner.pubkey()));
    assert_eq!(root_agent.bwc_stake, 12_000 * BWC_ONE);
}

/// Hardening 4a: claiming with nothing accrued is rejected.
#[test]
fn claim_dividend_rejects_when_nothing_accrued() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let root = env.owner.pubkey();
    env.register_agent(&owner, root, Some(root)).unwrap();

    let a_kp = Keypair::new();
    let a = a_kp.pubkey();
    env.svm.airdrop(&a, 1_000_000_000).unwrap();
    env.register_agent(&owner, a, None).unwrap();
    env.fund_reserve_direct(1_000 * BWC_ONE);

    let ud = Keypair::new();
    env.svm.airdrop(&ud.pubkey(), 1_000_000_000).unwrap();
    let user = ud.pubkey();
    env.set_referral(&owner, user, a).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &ud.pubkey());
    env.mint_usdt(&user_usdt, 1_000 * ONE);
    // A gets a 70 BWC stake, but no $400K split ran -> acc stays 0.
    env.user_deposit(&ud, user, a, root, user_usdt, 1_000 * ONE).unwrap();

    let cfg: Config = env.account(&env.config);
    assert_eq!(cfg.acc_usdt_per_bwc, 0);

    let res = env.claim_dividend(&a_kp);
    assert_err(res, "AmountZero");
}

/// Hardening 4b: a second immediate claim after a successful one is rejected.
#[test]
fn claim_dividend_rejects_double_claim() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let root = env.owner.pubkey();
    env.register_agent(&owner, root, Some(root)).unwrap();

    let a_kp = Keypair::new();
    let a = a_kp.pubkey();
    env.svm.airdrop(&a, 1_000_000_000).unwrap();
    env.register_agent(&owner, a, None).unwrap();
    env.fund_reserve_direct(1_000 * BWC_ONE);

    let ud = Keypair::new();
    env.svm.airdrop(&ud.pubkey(), 1_000_000_000).unwrap();
    let user = ud.pubkey();
    env.set_referral(&owner, user, a).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &ud.pubkey());
    env.mint_usdt(&user_usdt, 1_000 * ONE);
    env.user_deposit(&ud, user, a, root, user_usdt, 1_000 * ONE).unwrap();

    // Drive a $400K split so A actually accrues a dividend.
    let payer_usdt = env.create_ata(&env.usdt_mint.clone(), &owner.pubkey());
    env.mint_usdt(&payer_usdt, 400_000 * ONE);
    env.deposit_revenue(&owner, payer_usdt, 400_000 * ONE).unwrap();

    env.claim_dividend(&a_kp).unwrap();
    assert!(env.token_balance(&env.agent_usdt_ata(&a)) > 0);
    // Advance the blockhash so the re-claim is a distinct transaction (a byte-
    // identical re-send would be dropped as a duplicate signature before ever
    // reaching the program) and genuinely exercises the on-chain guard.
    env.svm.expire_blockhash();
    // Nothing new accrued -> the immediate re-claim is rejected by the program.
    let res = env.claim_dividend(&a_kp);
    assert_err(res, "AmountZero");
}

/// Hardening 5: sell-back is gated on the shared `buyback_budget` (the 70% pot).
/// With no revenue split, the budget is 0, so even a valid stake cannot sell.
#[test]
fn sell_back_rejects_when_budget_insufficient() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let root = env.owner.pubkey();
    env.register_agent(&owner, root, Some(root)).unwrap();

    let a_kp = Keypair::new();
    let a = a_kp.pubkey();
    env.svm.airdrop(&a, 1_000_000_000).unwrap();
    env.register_agent(&owner, a, None).unwrap();
    env.fund_reserve_direct(1_000 * BWC_ONE);

    let ud = Keypair::new();
    env.svm.airdrop(&ud.pubkey(), 1_000_000_000).unwrap();
    let user = ud.pubkey();
    env.set_referral(&owner, user, a).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &ud.pubkey());
    env.mint_usdt(&user_usdt, 1_000 * ONE);
    env.user_deposit(&ud, user, a, root, user_usdt, 1_000 * ONE).unwrap();
    // A has a 70 BWC stake, but no deposit_revenue ran -> buyback_budget == 0.
    let cfg: Config = env.account(&env.config);
    assert_eq!(cfg.buyback_budget, 0);

    let res = env.sell_back(&a_kp, 70 * BWC_ONE);
    assert_err(res, "InsufficientBuybackBudget");
}
