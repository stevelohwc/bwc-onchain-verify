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

fn init_reward_vault_ix(
    config: Pubkey,
    agent: Pubkey,
    bwc_mint: Pubkey,
    reward_vault: Pubkey,
    owner: Pubkey,
) -> Instruction {
    Instruction {
        program_id: bwc::id(),
        accounts: bwc::accounts::InitAgentRewardVault {
            owner,
            config,
            agent,
            bwc_mint,
            reward_vault,
            system_program: anchor_lang::system_program::ID,
            token_program: TOKEN_ID,
        }
        .to_account_metas(None),
        data: bwc::instruction::InitAgentRewardVault {}.data(),
    }
}

#[test]
fn owner_can_recreate_an_agent_reward_vault_after_closing_it() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let owner_pubkey = owner.pubkey();

    // Initialize only sets config.top_agent = owner as a field — the actual
    // Agent + reward_vault only exist once register_agent is called for it
    // (self-upline, since owner == config.top_agent).
    let top_authority = owner_pubkey;
    env.register_agent(&owner, top_authority, None)
        .expect("register_agent failed");
    let reward_vault = env.reward_vault_pda(&top_authority);
    assert!(env.account_exists(&reward_vault));

    let close = close_ix(env.config, reward_vault, owner_pubkey, owner_pubkey);
    env.send(&[close], &owner, &[]).expect("close failed");
    assert!(!env.account_exists(&reward_vault));

    let agent_pda = env.agent_pda(&top_authority);
    let init = init_reward_vault_ix(env.config, agent_pda, env.bwc_mint, reward_vault, owner_pubkey);
    env.send(&[init], &owner, &[])
        .expect("init_agent_reward_vault failed");

    assert!(env.account_exists(&reward_vault));
    assert_eq!(env.token_balance(&reward_vault), 0);
}

#[test]
fn init_agent_reward_vault_rejects_non_owner_signer() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let owner_pubkey = owner.pubkey();
    let top_authority = owner_pubkey;
    env.register_agent(&owner, top_authority, None)
        .expect("register_agent failed");
    let reward_vault = env.reward_vault_pda(&top_authority);

    let close = close_ix(env.config, reward_vault, owner_pubkey, owner_pubkey);
    env.send(&[close], &owner, &[]).expect("close failed");

    let intruder = Keypair::new();
    env.svm.airdrop(&intruder.pubkey(), 10_000_000_000).unwrap();

    let agent_pda = env.agent_pda(&top_authority);
    let ix = init_reward_vault_ix(env.config, agent_pda, env.bwc_mint, reward_vault, intruder.pubkey());
    let result = env.send(&[ix], &intruder, &[]);
    assert_err(result, "Unauthorized");
    assert!(!env.account_exists(&reward_vault));
}
