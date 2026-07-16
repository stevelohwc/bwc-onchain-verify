mod common;

use common::Env;
use governance::state::GovernanceConfig;
use solana_keypair::Keypair;
use solana_signer::Signer;
use trading::state::TradingConfig;

const USDT_ONE: u64 = 1_000_000;
const BWC_ONE: u64 = 100_000_000;

fn setup(env: &mut Env) {
    env.ensure_split_atas();
    env.ensure_agent_bwc_treasury_ata();
    env.ensure_fund_wallet_ata();
    let owner = env.owner.insecure_clone();
    env.init_commission_bwc_pool(&owner).expect("init_commission_bwc_pool");
    env.fund_commission_bwc_pool_direct(1_000 * BWC_ONE);
    pad_supply_to_genesis(env, 1_000 * BWC_ONE);
}

/// user_deposit's commission backing prices off live NTA (backing / supply)
/// now, not a fixed $1 peg. Mint the remainder of the ~20M genesis baseline
/// into a throwaway wallet so total supply lands exactly on
/// 20,000,000 * BWC_ONE and NTA settles at a clean $1.00 — matching
/// mainnet, where that supply already exists before any of this runs.
/// `already_minted` is whatever the test has minted elsewhere before
/// calling this.
fn pad_supply_to_genesis(env: &mut Env, already_minted: u64) {
    let genesis_supply = 20_000_000 * BWC_ONE;
    let padding = Keypair::new();
    env.svm.airdrop(&padding.pubkey(), 10_000_000_000).unwrap();
    let padding_bwc = env.create_ata(&env.bwc_mint.clone(), &padding.pubkey());
    env.mint_bwc(&padding_bwc, genesis_supply - already_minted);
}

fn fund_user(env: &mut Env, user: &Keypair, usdt_amount: u64) {
    env.svm.airdrop(&user.pubkey(), 10_000_000_000).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &user.pubkey());
    env.mint_usdt(&user_usdt, usdt_amount);
}

#[test]
fn deposit_lands_in_fund_wallet_and_backs_commission() {
    let mut env = Env::new();
    setup(&mut env);
    let user = Keypair::new();
    fund_user(&mut env, &user, 1_000 * USDT_ONE);

    env.user_deposit(&user, 1_000 * USDT_ONE).expect("deposit");

    // USDT stays in fund_wallet now — no automatic pass-through into
    // revenue_wallet/cumulative_revenue.
    assert_eq!(env.token_balance(&env.fund_wallet_ata()), 1_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.revenue_wallet), 0);
    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.cumulative_revenue, 0);

    // 10% of $1,000 = $100 worth of BWC (at the live ~$1.00 NTA — supply is
    // padded to genesis in setup()) moved into Agent BWC Treasury —
    // unconditional, regardless of whether this depositor has a referrer.
    assert_eq!(env.token_balance(&env.agent_bwc_treasury_ata()), 100 * BWC_ONE);
    assert_eq!(env.token_balance(&env.commission_bwc_pool_pda()), 900 * BWC_ONE);
}

#[test]
fn deposit_fails_when_commission_pool_cant_cover_the_computed_amount() {
    let mut env = Env::new();
    env.ensure_split_atas();
    env.ensure_agent_bwc_treasury_ata();
    env.ensure_fund_wallet_ata();
    let owner = env.owner.insecure_clone();
    env.init_commission_bwc_pool(&owner).expect("init_commission_bwc_pool");
    // A $1,000 deposit needs 100 BWC of commission backing (10% at the live
    // ~$1.00 NTA below); fund only 50.
    env.fund_commission_bwc_pool_direct(50 * BWC_ONE);
    pad_supply_to_genesis(&mut env, 50 * BWC_ONE);

    let user = Keypair::new();
    fund_user(&mut env, &user, 1_000 * USDT_ONE);

    let result = env.user_deposit(&user, 1_000 * USDT_ONE);
    common::assert_err(result, "InsufficientCommissionPoolBalance");

    // Full revert: the user's USDT never left.
    let user_usdt =
        anchor_spl::associated_token::get_associated_token_address(&user.pubkey(), &env.usdt_mint.clone());
    assert_eq!(env.token_balance(&user_usdt), 1_000 * USDT_ONE);
}

#[test]
fn deposit_respects_a_changed_commission_schedule() {
    // Confirms the on-chain read of CommissionSchedule.bps actually drives
    // the computed amount, not a hardcoded value — set a smaller schedule
    // via governance and confirm the transferred BWC shrinks accordingly.
    let mut env = Env::new();
    setup(&mut env);
    let owner = env.owner.insecure_clone();
    env.set_commission_schedule(&owner, vec![500]).expect("set 5% single-level schedule");

    let user = Keypair::new();
    fund_user(&mut env, &user, 1_000 * USDT_ONE);
    env.user_deposit(&user, 1_000 * USDT_ONE).expect("deposit");

    // 5% of $1,000 = $50 worth of BWC.
    assert_eq!(env.token_balance(&env.agent_bwc_treasury_ata()), 50 * BWC_ONE);
}

#[test]
fn deposit_at_100_percent_commission_schedule_converts_entire_deposit_to_bwc() {
    // Boundary-PASSING case of the InvalidCommissionSchedule guard:
    // total_referral_bps == 10_000 (exactly 100%) is a confirmed-valid,
    // reachable schedule per set_commission_schedule — the whole deposit
    // should convert 1:1 to BWC into the Agent BWC Treasury.
    //
    // Doesn't use the shared `setup()` (which pads supply to genesis
    // assuming only its own 1_000 BWC commission-pool funding) since this
    // test needs a bigger pool (10_000 BWC, to comfortably cover a 100%
    // commission rate) funded before supply is padded — otherwise NTA
    // wouldn't land on a clean $1.00.
    let mut env = Env::new();
    env.ensure_split_atas();
    env.ensure_agent_bwc_treasury_ata();
    env.ensure_fund_wallet_ata();
    let owner = env.owner.insecure_clone();
    env.init_commission_bwc_pool(&owner).expect("init_commission_bwc_pool");
    // 100% of $1,000 = 1,000 BWC of commission backing needed; fund 10,000 to
    // be safe against future changes.
    env.fund_commission_bwc_pool_direct(10_000 * BWC_ONE);
    pad_supply_to_genesis(&mut env, 10_000 * BWC_ONE);
    env.set_commission_schedule(&owner, vec![10_000]).expect("set 100% single-level schedule");

    let user = Keypair::new();
    fund_user(&mut env, &user, 1_000 * USDT_ONE);
    env.user_deposit(&user, 1_000 * USDT_ONE).expect("deposit");

    // 100% of $1,000 = $1,000 worth of BWC at the live ~$1.00 NTA — the
    // entire deposit converts 1:1 to BWC into the Agent BWC Treasury.
    assert_eq!(env.token_balance(&env.agent_bwc_treasury_ata()), 1_000 * BWC_ONE);
}

#[test]
fn deposit_skips_the_commission_transfer_entirely_when_schedule_is_empty() {
    let mut env = Env::new();
    setup(&mut env);
    let owner = env.owner.insecure_clone();
    env.set_commission_schedule(&owner, vec![]).expect("set empty schedule");

    let user = Keypair::new();
    fund_user(&mut env, &user, 1_000 * USDT_ONE);
    env.user_deposit(&user, 1_000 * USDT_ONE).expect("deposit should succeed with a zero commission rate");

    assert_eq!(env.token_balance(&env.agent_bwc_treasury_ata()), 0);
    assert_eq!(env.token_balance(&env.commission_bwc_pool_pda()), 1_000 * BWC_ONE);
}

#[test]
fn governance_config_is_readable_cross_program_from_trading() {
    // Sanity check that trading's cross-program read constraint resolves —
    // if this fails, every other test in this file fails too, so it's
    // useful to see this one's specific error first.
    let env = Env::new();
    let gov: GovernanceConfig = env.account(&env.governance_config);
    assert_eq!(gov.owner, env.owner.pubkey());
}
