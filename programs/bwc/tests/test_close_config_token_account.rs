mod common;

use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::{InstructionData, ToAccountMetas};
use common::*;
use litesvm_token::TOKEN_ID;
use solana_keypair::Keypair;
use solana_pubkey::Pubkey;
use solana_signer::Signer;

fn close_ix(config: Pubkey, token_account: Pubkey, destination: Pubkey, owner: Pubkey) -> Instruction {
    Instruction {
        program_id: bwc::id(),
        accounts: bwc::accounts::CloseConfigTokenAccount {
            owner,
            config,
            token_account,
            destination,
            token_program: TOKEN_ID,
        }
        .to_account_metas(None),
        data: bwc::instruction::CloseConfigTokenAccount {}.data(),
    }
}

#[test]
fn owner_can_close_an_empty_config_authority_token_account() {
    let mut env = Env::new();
    assert!(env.account_exists(&env.agent_reserve));

    let owner = env.owner.insecure_clone();
    let owner_pubkey = owner.pubkey();
    let ix = close_ix(env.config, env.agent_reserve, owner_pubkey, owner_pubkey);
    env.send(&[ix], &owner, &[])
        .expect("close_config_token_account failed");

    assert!(!env.account_exists(&env.agent_reserve));
}

#[test]
fn close_rejects_a_non_empty_account() {
    let mut env = Env::new();
    env.fund_reserve_direct(1_000 * ONE);
    assert!(env.token_balance(&env.agent_reserve) > 0);

    let owner = env.owner.insecure_clone();
    let owner_pubkey = owner.pubkey();
    let ix = close_ix(env.config, env.agent_reserve, owner_pubkey, owner_pubkey);
    let result = env.send(&[ix], &owner, &[]);
    assert_err(result, "AccountNotEmpty");
    assert!(env.account_exists(&env.agent_reserve));
}

#[test]
fn close_rejects_non_owner_signer() {
    let mut env = Env::new();

    let intruder = Keypair::new();
    env.svm.airdrop(&intruder.pubkey(), 10_000_000_000).unwrap();

    let ix = close_ix(env.config, env.agent_reserve, intruder.pubkey(), intruder.pubkey());
    let result = env.send(&[ix], &intruder, &[]);
    assert_err(result, "Unauthorized");
    assert!(env.account_exists(&env.agent_reserve));
}
