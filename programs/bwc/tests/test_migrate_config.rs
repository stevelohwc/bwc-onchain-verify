mod common;

use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::{AnchorSerialize, Discriminator, InstructionData, Space, ToAccountMetas};
use bwc::state::Config;
use bwc::ConfigLegacy;
use common::*;
use solana_account::Account as SvmAccount;
use solana_keypair::Keypair;
use solana_pubkey::Pubkey;
use solana_signer::Signer;

/// Byte-encode a `ConfigLegacy` value the same way the real, still-deployed
/// legacy program would have (discriminator + Borsh body) — the exact shape
/// `migrate_config` expects to read.
fn legacy_bytes(cfg: &ConfigLegacy) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(<Config as Discriminator>::DISCRIMINATOR);
    cfg.serialize(&mut buf).unwrap();
    buf
}

fn seed_legacy_config(env: &mut Env, cfg: &ConfigLegacy) {
    let data = legacy_bytes(cfg);
    let rent = env.svm.minimum_balance_for_rent_exemption(data.len());
    env.svm
        .set_account(
            env.config,
            SvmAccount {
                lamports: rent,
                data,
                owner: bwc::id(),
                executable: false,
                rent_epoch: u64::MAX,
            },
        )
        .unwrap();
}

fn migrate_config_ix(config: Pubkey, owner: Pubkey) -> Instruction {
    Instruction {
        program_id: bwc::id(),
        accounts: bwc::accounts::MigrateConfig {
            owner,
            config,
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
        data: bwc::instruction::MigrateConfig {}.data(),
    }
}

/// Real values captured from the live devnet Config account at
/// 2sqysa92UTRxsjTr2Jbc8t8YdWnr7Lpb3zFLCynQonvN on 2026-07-02 (only `owner`
/// swapped for a local test keypair, since the real one can't sign in a
/// test) — exercises the migration against genuine production numbers
/// instead of toy data.
fn real_production_legacy(owner: Pubkey) -> ConfigLegacy {
    ConfigLegacy {
        owner,
        matcher: Pubkey::from_str_const("88EzTfP4A4dMDpFxrbZWonYGh7Uz7XkvGAU4p86UaKES"),
        bwc_mint: Pubkey::from_str_const("2yAEUgBLzndFGJf4v4Qvo3wuXfXnveaLK9CKL7dugY5T"),
        usdt_mint: Pubkey::from_str_const("GheRfb7Pg4iu6QjFvvvxCr99566T8vz3DPeCtExeSVNE"),
        fund_wallet: Pubkey::from_str_const("GVQnmpVVW14sVL1UdNRntLovrELtBHCTQwuLjPtDmtza"),
        ops_wallet: Pubkey::from_str_const("zhTtQm8mDCTWTPpsiz3u5DvqtkHeczxbRncaUrcwpuY"),
        agent_wallet: Pubkey::from_str_const("5Nj4qCT28CsnL9AG6RLErUyW1PyE3ez3ahqKrd968Qq4"),
        trade_fee_bps: 0,
        cancel_fee_bps: 10,
        mint_fee_bps: 100,
        paused: false,
        total_burned: 554_596_550_000,
        buyback_budget: 481_304_720_000,
        cumulative_revenue: 1_482_202_000_000,
        buyback_events: 4,
        bump: 255,
    }
}

#[test]
fn migrate_config_preserves_real_production_values_and_defaults_new_fields() {
    let mut env = Env::new();
    let legacy = real_production_legacy(env.owner.pubkey());
    seed_legacy_config(&mut env, &legacy);

    let ix = migrate_config_ix(env.config, env.owner.pubkey());
    let owner = env.owner.insecure_clone();
    env.send(&[ix], &owner, &[]).expect("migrate_config failed");

    let raw = env.svm.get_account(&env.config).unwrap();
    assert_eq!(raw.data.len(), 8 + Config::INIT_SPACE);

    let cfg: Config = env.account(&env.config);
    assert_eq!(cfg.owner, legacy.owner);
    assert_eq!(cfg.matcher, legacy.matcher);
    assert_eq!(cfg.bwc_mint, legacy.bwc_mint);
    assert_eq!(cfg.usdt_mint, legacy.usdt_mint);
    assert_eq!(cfg.ops_wallet, legacy.ops_wallet);
    assert_eq!(cfg.agent_wallet, legacy.agent_wallet);
    assert_eq!(cfg.trade_fee_bps, legacy.trade_fee_bps);
    assert_eq!(cfg.cancel_fee_bps, legacy.cancel_fee_bps);
    assert_eq!(cfg.paused, legacy.paused);
    assert_eq!(cfg.total_burned, legacy.total_burned);
    assert_eq!(cfg.buyback_budget, legacy.buyback_budget);
    assert_eq!(cfg.cumulative_revenue, legacy.cumulative_revenue);
    assert_eq!(cfg.buyback_events, legacy.buyback_events);
    assert_eq!(cfg.bump, legacy.bump);

    // Agent-rewards fields didn't exist pre-migration — must default cleanly.
    assert_eq!(cfg.top_agent, Pubkey::default());
    assert_eq!(cfg.acc_usdt_per_bwc, 0);
    assert_eq!(cfg.total_agent_bwc, 0);
    assert_eq!(cfg.dividend_carry, 0);
}

#[test]
fn migrate_config_rejects_non_owner_signer() {
    let mut env = Env::new();
    let legacy = real_production_legacy(env.owner.pubkey());
    seed_legacy_config(&mut env, &legacy);

    let intruder = Keypair::new();
    env.svm.airdrop(&intruder.pubkey(), 10_000_000_000).unwrap();

    let ix = migrate_config_ix(env.config, intruder.pubkey());
    let result = env.send(&[ix], &intruder, &[]);
    assert_err(result, "Unauthorized");

    // Must not have been touched — still the legacy size.
    let raw = env.svm.get_account(&env.config).unwrap();
    assert_eq!(raw.data.len(), 8 + 260);
}

#[test]
fn migrate_config_is_not_silently_re_runnable_on_an_already_migrated_account() {
    let mut env = Env::new();
    let legacy = real_production_legacy(env.owner.pubkey());
    seed_legacy_config(&mut env, &legacy);

    let owner = env.owner.insecure_clone();
    env.send(&[migrate_config_ix(env.config, env.owner.pubkey())], &owner, &[])
        .expect("first migration failed");

    // Second attempt on the now-current-layout account must fail cleanly,
    // not silently misread the first 260 bytes and corrupt the account.
    // Force a fresh blockhash first — an identical second tx on the same
    // blockhash is rejected by LiteSVM's own replay protection before it
    // ever reaches the program, which isn't the thing under test here.
    env.svm.expire_blockhash();
    let before: Config = env.account(&env.config);
    let result = env.send(&[migrate_config_ix(env.config, env.owner.pubkey())], &owner, &[]);
    assert_err(result, "ConfigAlreadyMigrated");

    let after: Config = env.account(&env.config);
    assert_eq!(before.total_burned, after.total_burned);
    assert_eq!(before.buyback_budget, after.buyback_budget);
    assert_eq!(before.cumulative_revenue, after.cumulative_revenue);
}

#[test]
fn migrated_config_is_fully_usable_by_the_rest_of_the_program() {
    let mut env = Env::new();
    let legacy = real_production_legacy(env.owner.pubkey());
    seed_legacy_config(&mut env, &legacy);

    let owner = env.owner.insecure_clone();
    env.send(&[migrate_config_ix(env.config, env.owner.pubkey())], &owner, &[])
        .expect("migration failed");

    // set_config (any Config-touching instruction) must work normally on the
    // migrated account — proves it's fully compatible with the rest of the
    // program, not just readable by migrate_config itself.
    let new_top_agent = Keypair::new().pubkey();
    env.set_top_agent(&owner, new_top_agent)
        .expect("set_top_agent failed");
    let cfg: Config = env.account(&env.config);
    assert_eq!(cfg.top_agent, new_top_agent);

    // Sanity: fee/paused fields untouched by that call.
    assert_eq!(cfg.trade_fee_bps, legacy.trade_fee_bps);
    assert_eq!(cfg.cancel_fee_bps, legacy.cancel_fee_bps);
}
