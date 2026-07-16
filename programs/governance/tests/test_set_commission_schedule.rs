mod common;

use common::{assert_err, Env};
use governance::state::CommissionSchedule;
use solana_keypair::Keypair;
use solana_signer::Signer;

#[test]
fn owner_can_grow_the_schedule_to_three_levels() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();

    env.set_commission_schedule(&owner, vec![500, 300, 200])
        .expect("set_commission_schedule failed");

    let schedule: CommissionSchedule = env.account(&env.commission_schedule);
    assert_eq!(schedule.bps, vec![500, 300, 200]);
}

#[test]
fn matcher_can_shrink_the_schedule_to_one_level() {
    let mut env = Env::new();
    let matcher = env.matcher.insecure_clone();

    env.set_commission_schedule(&matcher, vec![1_000])
        .expect("set_commission_schedule failed");

    let schedule: CommissionSchedule = env.account(&env.commission_schedule);
    assert_eq!(schedule.bps, vec![1_000]);
}

#[test]
fn schedule_cannot_exceed_the_max_level_sanity_cap() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();

    let result = env.set_commission_schedule(&owner, vec![100; 21]);

    assert_err(result, "ScheduleTooLong");
}

#[test]
fn schedule_bps_cannot_sum_above_ten_thousand() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();

    let result = env.set_commission_schedule(&owner, vec![6_000, 5_000]);

    assert_err(result, "ScheduleBpsTooHigh");
}

#[test]
fn neither_owner_nor_matcher_signer_is_rejected() {
    let mut env = Env::new();
    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();

    let result = env.set_commission_schedule(&attacker, vec![700, 300]);

    assert_err(result, "Unauthorized");
}

#[test]
fn realloc_actually_changes_the_account_data_length_on_chain() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();

    // Initial state: 2 levels -> space_for(2) = 17 bytes.
    let before_len = env.svm.get_account(&env.commission_schedule).unwrap().data.len();
    assert_eq!(before_len, CommissionSchedule::space_for(2));

    // Grow to 3 levels -> space_for(3) = 19 bytes.
    env.set_commission_schedule(&owner, vec![500, 300, 200]).expect("grow failed");
    let grown_len = env.svm.get_account(&env.commission_schedule).unwrap().data.len();
    assert_eq!(grown_len, CommissionSchedule::space_for(3));
    assert_eq!(grown_len, before_len + 2);

    // Shrink to 1 level -> space_for(1) = 15 bytes.
    env.set_commission_schedule(&owner, vec![1_000]).expect("shrink failed");
    let shrunk_len = env.svm.get_account(&env.commission_schedule).unwrap().data.len();
    assert_eq!(shrunk_len, CommissionSchedule::space_for(1));
    assert_eq!(shrunk_len, grown_len - 4);

    // Data is correct after both resizes, not stale/zeroed garbage.
    let schedule: CommissionSchedule = env.account(&env.commission_schedule);
    assert_eq!(schedule.bps, vec![1_000]);
}

#[test]
fn unauthorized_realloc_attempt_with_different_length_is_fully_reverted() {
    let mut env = Env::new();
    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();

    let before_len = env.svm.get_account(&env.commission_schedule).unwrap().data.len();

    // 5 levels != the initial 2 levels, so the realloc constraint's
    // lamport-transfer/resize branch actually runs inside `try_accounts`
    // (before the handler's `require!` auth check executes).
    let result = env.set_commission_schedule(&attacker, vec![100, 100, 100, 100, 100]);

    assert_err(result, "Unauthorized");

    // Instruction-level atomicity: even though realloc's account-resize
    // logic ran before the auth check failed, the whole transaction is
    // reverted, so on-chain state must be byte-for-byte unchanged.
    let after_len = env.svm.get_account(&env.commission_schedule).unwrap().data.len();
    assert_eq!(after_len, before_len);
    assert_eq!(after_len, CommissionSchedule::space_for(2));

    let schedule: CommissionSchedule = env.account(&env.commission_schedule);
    assert_eq!(schedule.bps, vec![700, 300]);
}
