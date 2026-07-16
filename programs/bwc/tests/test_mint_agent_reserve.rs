mod common;

use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::{InstructionData, ToAccountMetas};
use common::*;
use litesvm_token::spl_token::instruction::AuthorityType;
use litesvm_token::{SetAuthority, TOKEN_ID};
use solana_keypair::Keypair;
use solana_pubkey::Pubkey;
use solana_signer::Signer;

/// Reassign the test bwc_mint's authority from `owner` to the Config PDA —
/// mirrors the real devnet deployment, where the external mint's authority
/// is the Config PDA itself (an unused artifact of how it was created), not
/// a plain keypair. `mint_agent_reserve` only works when this holds.
fn hand_mint_authority_to_config(env: &mut Env) {
    let owner = env.owner.insecure_clone();
    let bwc_mint = env.bwc_mint;
    let config = env.config;
    SetAuthority::new(&mut env.svm, &owner, &bwc_mint, AuthorityType::MintTokens)
        .new_authority(&config)
        .send()
        .expect("reassigning mint authority failed");
}

fn mint_agent_reserve_ix(
    config: Pubkey,
    bwc_mint: Pubkey,
    agent_reserve: Pubkey,
    owner: Pubkey,
    amount: u64,
) -> Instruction {
    Instruction {
        program_id: bwc::id(),
        accounts: bwc::accounts::MintAgentReserve {
            owner,
            config,
            bwc_mint,
            agent_reserve,
            token_program: TOKEN_ID,
        }
        .to_account_metas(None),
        data: bwc::instruction::MintAgentReserve { amount }.data(),
    }
}

#[test]
fn owner_can_mint_bwc_straight_into_agent_reserve() {
    let mut env = Env::new();
    hand_mint_authority_to_config(&mut env);
    assert_eq!(env.token_balance(&env.agent_reserve), 0);

    let owner = env.owner.insecure_clone();
    let ix = mint_agent_reserve_ix(env.config, env.bwc_mint, env.agent_reserve, owner.pubkey(), 1_000 * ONE);
    env.send(&[ix], &owner, &[])
        .expect("mint_agent_reserve failed");

    assert_eq!(env.token_balance(&env.agent_reserve), 1_000 * ONE);
}

#[test]
fn mint_agent_reserve_rejects_non_owner_signer() {
    let mut env = Env::new();

    let intruder = Keypair::new();
    env.svm.airdrop(&intruder.pubkey(), 10_000_000_000).unwrap();

    let ix = mint_agent_reserve_ix(env.config, env.bwc_mint, env.agent_reserve, intruder.pubkey(), 1_000 * ONE);
    let result = env.send(&[ix], &intruder, &[]);
    assert_err(result, "Unauthorized");
    assert_eq!(env.token_balance(&env.agent_reserve), 0);
}

#[test]
fn mint_agent_reserve_rejects_zero_amount() {
    let mut env = Env::new();

    let owner = env.owner.insecure_clone();
    let ix = mint_agent_reserve_ix(env.config, env.bwc_mint, env.agent_reserve, owner.pubkey(), 0);
    let result = env.send(&[ix], &owner, &[]);
    assert_err(result, "AmountZero");
}
