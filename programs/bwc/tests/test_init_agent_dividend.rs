mod common;

use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::{InstructionData, ToAccountMetas};
use common::*;
use litesvm_token::TOKEN_ID;
use solana_account::Account as SvmAccount;
use solana_keypair::Keypair;
use solana_pubkey::Pubkey;
use solana_signer::Signer;

/// Overwrite `agent_dividend` with a zero-lamport, system-owned account — the
/// on-chain shape of a PDA address that was derived but never actually
/// created. Mirrors the real devnet deployment: `initialize` ran under the
/// pre-agent-rewards program (before `agent_dividend` existed in its account
/// list), so this PDA was simply never created there.
fn un_initialize_agent_dividend(env: &mut Env) {
    env.svm
        .set_account(
            env.agent_dividend,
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

fn init_agent_dividend_ix(
    config: Pubkey,
    usdt_mint: Pubkey,
    agent_dividend: Pubkey,
    owner: Pubkey,
) -> Instruction {
    Instruction {
        program_id: bwc::id(),
        accounts: bwc::accounts::InitAgentDividend {
            owner,
            config,
            usdt_mint,
            agent_dividend,
            system_program: anchor_lang::system_program::ID,
            token_program: TOKEN_ID,
        }
        .to_account_metas(None),
        data: bwc::instruction::InitAgentDividend {}.data(),
    }
}

#[test]
fn deposit_revenue_fails_until_init_agent_dividend_backfills_the_missing_pda() {
    let mut env = Env::new();
    un_initialize_agent_dividend(&mut env);
    assert!(!env.account_exists(&env.agent_dividend));

    // Reproduces the live bug: DepositRevenue can't run against a config
    // that predates the agent_dividend PDA. Payer needs its own USDT ATA,
    // distinct from `ops_usdt` (DepositRevenue's own 10%-tranche account) —
    // reusing it would trip Anchor's duplicate-mutable-account check.
    let payer = env.owner.insecure_clone();
    let owner_pubkey = env.owner.pubkey();
    let usdt_mint = env.usdt_mint;
    let payer_usdt = env.create_ata(&usdt_mint, &owner_pubkey);
    env.mint_usdt(&payer_usdt, 1_000 * ONE);
    let result = env.deposit_revenue(&payer, payer_usdt, 1_000 * ONE);
    assert_err(result, "AccountNotInitialized");

    let owner = env.owner.insecure_clone();
    let ix = init_agent_dividend_ix(env.config, env.usdt_mint, env.agent_dividend, owner.pubkey());
    env.send(&[ix], &owner, &[])
        .expect("init_agent_dividend failed");

    assert!(env.account_exists(&env.agent_dividend));
    assert_eq!(env.token_balance(&env.agent_dividend), 0);

    // Now fully usable by the rest of the program. Fresh blockhash: an
    // identical retry of the earlier failed tx would otherwise be rejected
    // by LiteSVM's own replay protection before reaching the program.
    env.svm.expire_blockhash();
    env.deposit_revenue(&payer, payer_usdt, 1_000 * ONE)
        .expect("deposit_revenue should succeed once agent_dividend exists");
}

#[test]
fn init_agent_dividend_rejects_non_owner_signer() {
    let mut env = Env::new();
    un_initialize_agent_dividend(&mut env);

    let intruder = Keypair::new();
    env.svm.airdrop(&intruder.pubkey(), 10_000_000_000).unwrap();

    let ix = init_agent_dividend_ix(env.config, env.usdt_mint, env.agent_dividend, intruder.pubkey());
    let result = env.send(&[ix], &intruder, &[]);
    assert_err(result, "Unauthorized");
    assert!(!env.account_exists(&env.agent_dividend));
}
