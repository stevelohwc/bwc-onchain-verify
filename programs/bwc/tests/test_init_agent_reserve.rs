mod common;

use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::{InstructionData, ToAccountMetas};
use common::*;
use litesvm_token::TOKEN_ID;
use solana_account::Account as SvmAccount;
use solana_keypair::Keypair;
use solana_pubkey::Pubkey;
use solana_signer::Signer;

/// Overwrite `agent_reserve` with a zero-lamport, system-owned account — the
/// on-chain shape of a PDA address that was derived but never actually
/// created. Mirrors the real devnet deployment: `initialize` ran under the
/// pre-agent-rewards program (before `agent_reserve` existed in its account
/// list), so this PDA was simply never created there.
fn un_initialize_agent_reserve(env: &mut Env) {
    env.svm
        .set_account(
            env.agent_reserve,
            SvmAccount {
                lamports: 0,
                data: vec![],
                owner: anchor_lang::solana_program::system_program::ID,
                executable: false,
                rent_epoch: u64::MAX,
            },
        )
        .unwrap();
}

fn init_agent_reserve_ix(
    config: Pubkey,
    bwc_mint: Pubkey,
    agent_reserve: Pubkey,
    owner: Pubkey,
) -> Instruction {
    Instruction {
        program_id: bwc::id(),
        accounts: bwc::accounts::InitAgentReserve {
            owner,
            config,
            bwc_mint,
            agent_reserve,
            system_program: anchor_lang::system_program::ID,
            token_program: TOKEN_ID,
        }
        .to_account_metas(None),
        data: bwc::instruction::InitAgentReserve {}.data(),
    }
}

#[test]
fn fund_reserve_fails_until_init_agent_reserve_backfills_the_missing_pda() {
    let mut env = Env::new();
    un_initialize_agent_reserve(&mut env);
    assert!(!env.account_exists(&env.agent_reserve));

    // Reproduces the live bug: FundReserve can't run against a config that
    // predates the agent_reserve PDA.
    let owner = env.owner.insecure_clone();
    let owner_pubkey = owner.pubkey();
    let bwc_mint = env.bwc_mint;
    let funder_bwc = env.create_ata(&bwc_mint, &owner_pubkey);
    env.mint_bwc(&funder_bwc, 1_000 * ONE);
    let result = env.fund_reserve(&owner, funder_bwc, 1_000 * ONE);
    assert_err(result, "AccountNotInitialized");

    let ix = init_agent_reserve_ix(env.config, env.bwc_mint, env.agent_reserve, owner.pubkey());
    env.send(&[ix], &owner, &[])
        .expect("init_agent_reserve failed");

    assert!(env.account_exists(&env.agent_reserve));
    assert_eq!(env.token_balance(&env.agent_reserve), 0);

    // Now fully usable by the rest of the program. Fresh blockhash: an
    // identical retry of the earlier failed tx would otherwise be rejected
    // by LiteSVM's own replay protection before reaching the program.
    env.svm.expire_blockhash();
    env.fund_reserve(&owner, funder_bwc, 1_000 * ONE)
        .expect("fund_reserve should succeed once agent_reserve exists");
}

#[test]
fn init_agent_reserve_rejects_non_owner_signer() {
    let mut env = Env::new();
    un_initialize_agent_reserve(&mut env);

    let intruder = Keypair::new();
    env.svm.airdrop(&intruder.pubkey(), 10_000_000_000).unwrap();

    let ix = init_agent_reserve_ix(env.config, env.bwc_mint, env.agent_reserve, intruder.pubkey());
    let result = env.send(&[ix], &intruder, &[]);
    assert_err(result, "Unauthorized");
    assert!(!env.account_exists(&env.agent_reserve));
}
