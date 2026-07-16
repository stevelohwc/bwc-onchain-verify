mod common;

use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::{AccountDeserialize, InstructionData, ToAccountMetas};
use bwc::state::Config;
use common::*;
use litesvm_token::CreateMint;
use solana_keypair::Keypair;
use solana_pubkey::Pubkey;
use solana_signer::Signer;

fn set_bwc_mint_ix(config: Pubkey, new_bwc_mint: Pubkey, owner: Pubkey) -> Instruction {
    Instruction {
        program_id: bwc::id(),
        accounts: bwc::accounts::SetBwcMint { owner, config, new_bwc_mint }.to_account_metas(None),
        data: bwc::instruction::SetBwcMint {}.data(),
    }
}

fn config_bwc_mint(env: &Env) -> Pubkey {
    let acct = env.svm.get_account(&env.config).unwrap();
    let cfg = Config::try_deserialize(&mut acct.data.as_slice()).unwrap();
    cfg.bwc_mint
}

#[test]
fn owner_can_repoint_config_at_a_new_8dp_mint() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let new_mint = CreateMint::new(&mut env.svm, &owner).decimals(8).send().unwrap();

    let ix = set_bwc_mint_ix(env.config, new_mint, owner.pubkey());
    env.send(&[ix], &owner, &[]).expect("set_bwc_mint failed");

    assert_eq!(config_bwc_mint(&env), new_mint);
}

#[test]
fn set_bwc_mint_rejects_wrong_decimals() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let bad_mint = CreateMint::new(&mut env.svm, &owner).decimals(6).send().unwrap();

    let old_mint = config_bwc_mint(&env);
    let ix = set_bwc_mint_ix(env.config, bad_mint, owner.pubkey());
    let result = env.send(&[ix], &owner, &[]);
    assert_err(result, "WrongDecimals");
    assert_eq!(config_bwc_mint(&env), old_mint);
}

#[test]
fn set_bwc_mint_rejects_non_owner_signer() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let new_mint = CreateMint::new(&mut env.svm, &owner).decimals(8).send().unwrap();

    let intruder = Keypair::new();
    env.svm.airdrop(&intruder.pubkey(), 10_000_000_000).unwrap();

    let old_mint = config_bwc_mint(&env);
    let ix = set_bwc_mint_ix(env.config, new_mint, intruder.pubkey());
    let result = env.send(&[ix], &intruder, &[]);
    assert_err(result, "Unauthorized");
    assert_eq!(config_bwc_mint(&env), old_mint);
}
