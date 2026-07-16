mod common;

use bwc::constants::*;
use bwc::state::*;
use common::*;
use solana_signer::Signer;

#[test]
fn initialize_sets_config_and_creates_revenue_vault() {
    let env = Env::new();

    // Supply is 0 — the external mint starts empty; sellers get BWC via mint_bwc.
    assert_eq!(env.bwc_supply(), 0);

    let config: Config = env.account(&env.config);
    assert_eq!(config.owner, env.owner.pubkey());
    assert_eq!(config.matcher, env.matcher.pubkey());
    assert_eq!(config.usdt_mint, env.usdt_mint);
    assert_eq!(config.bwc_mint, env.bwc_mint);
    assert_eq!(config.ops_wallet, env.ops);
    assert_eq!(config.agent_wallet, env.agent);
    assert_eq!(config.trade_fee_bps, DEFAULT_TRADE_FEE_BPS);
    assert_eq!(config.cancel_fee_bps, DEFAULT_CANCEL_FEE_BPS);
    assert!(!config.paused);
    assert_eq!(config.total_burned, 0);
    assert_eq!(config.buyback_budget, 0);
    assert_eq!(config.cumulative_revenue, 0);
    assert_eq!(config.buyback_events, 0);

    // Revenue vault must exist.
    assert!(env.account_exists(&env.revenue_vault));
    assert_eq!(env.token_balance(&env.revenue_vault), 0);
}

#[test]
fn initialize_rejects_wrong_bwc_decimals() {
    use anchor_lang::solana_program::instruction::Instruction;
    use anchor_lang::{InstructionData, ToAccountMetas};
    use bwc::instructions::InitArgs;
    use litesvm_token::{CreateMint, TOKEN_ID};
    use litesvm::LiteSVM;
    use solana_keypair::Keypair;
    use solana_signer::Signer as _;
    use solana_message::{Message, VersionedMessage};
    use solana_transaction::versioned::VersionedTransaction;

    let mut svm = LiteSVM::new();
    svm.add_program(
        bwc::id(),
        include_bytes!("../../../target/deploy/bwc.so"),
    )
    .unwrap();

    let owner = Keypair::new();
    let matcher = Keypair::new();
    let ops = Keypair::new().pubkey();
    let agent = Keypair::new().pubkey();
    svm.airdrop(&owner.pubkey(), 10_000_000_000).unwrap();

    // 6dp mint used where 8dp is required → must fail WrongDecimals.
    let bad_bwc_mint = CreateMint::new(&mut svm, &owner)
        .decimals(6)
        .send()
        .unwrap();
    let usdt_mint = CreateMint::new(&mut svm, &owner)
        .decimals(6)
        .send()
        .unwrap();

    let config = pda(&[CONFIG_SEED]);
    let revenue_vault = pda(&[REVENUE_VAULT_SEED]);
    let agent_reserve = pda(&[AGENT_RESERVE_SEED]);
    let agent_dividend = pda(&[AGENT_DIVIDEND_SEED]);

    let ix = Instruction {
        program_id: bwc::id(),
        accounts: bwc::accounts::Initialize {
            payer: owner.pubkey(),
            config,
            bwc_mint: bad_bwc_mint,
            usdt_mint,
            revenue_vault,
            agent_reserve,
            agent_dividend,
            system_program: anchor_lang::system_program::ID,
            token_program: TOKEN_ID,
        }
        .to_account_metas(None),
        data: bwc::instruction::Initialize {
            args: InitArgs {
                matcher: matcher.pubkey(),
                ops_wallet: ops,
                agent_wallet: agent,
            },
        }
        .data(),
    };

    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&owner.pubkey()), &blockhash);
    let tx =
        VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[&owner]).unwrap();
    let result = svm.send_transaction(tx);
    assert_err(result, "WrongDecimals");
}

#[test]
fn initialize_rejects_wrong_usdt_decimals() {
    use anchor_lang::solana_program::instruction::Instruction;
    use anchor_lang::{InstructionData, ToAccountMetas};
    use bwc::instructions::InitArgs;
    use litesvm_token::{CreateMint, TOKEN_ID};
    use litesvm::LiteSVM;
    use solana_keypair::Keypair;
    use solana_signer::Signer as _;
    use solana_message::{Message, VersionedMessage};
    use solana_transaction::versioned::VersionedTransaction;

    let mut svm = LiteSVM::new();
    svm.add_program(
        bwc::id(),
        include_bytes!("../../../target/deploy/bwc.so"),
    )
    .unwrap();

    let owner = Keypair::new();
    let matcher = Keypair::new();
    let ops = Keypair::new().pubkey();
    let agent = Keypair::new().pubkey();
    svm.airdrop(&owner.pubkey(), 10_000_000_000).unwrap();

    // Valid 8dp BWC mint, but USDT has 8dp instead of the required 6dp → WrongDecimals.
    let bwc_mint = CreateMint::new(&mut svm, &owner)
        .decimals(8)
        .send()
        .unwrap();
    let bad_usdt_mint = CreateMint::new(&mut svm, &owner)
        .decimals(8)
        .send()
        .unwrap();

    let config = pda(&[CONFIG_SEED]);
    let revenue_vault = pda(&[REVENUE_VAULT_SEED]);
    let agent_reserve = pda(&[AGENT_RESERVE_SEED]);
    let agent_dividend = pda(&[AGENT_DIVIDEND_SEED]);

    let ix = Instruction {
        program_id: bwc::id(),
        accounts: bwc::accounts::Initialize {
            payer: owner.pubkey(),
            config,
            bwc_mint,
            usdt_mint: bad_usdt_mint,
            revenue_vault,
            agent_reserve,
            agent_dividend,
            system_program: anchor_lang::system_program::ID,
            token_program: TOKEN_ID,
        }
        .to_account_metas(None),
        data: bwc::instruction::Initialize {
            args: InitArgs {
                matcher: matcher.pubkey(),
                ops_wallet: ops,
                agent_wallet: agent,
            },
        }
        .data(),
    };

    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&owner.pubkey()), &blockhash);
    let tx =
        VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[&owner]).unwrap();
    let result = svm.send_transaction(tx);
    assert_err(result, "WrongDecimals");
}

#[test]
fn initialize_rejects_duplicate_wallets() {
    use anchor_lang::solana_program::instruction::Instruction;
    use anchor_lang::{InstructionData, ToAccountMetas};
    use bwc::instructions::InitArgs;
    use litesvm_token::{CreateMint, TOKEN_ID};
    use litesvm::LiteSVM;
    use solana_keypair::Keypair;
    use solana_signer::Signer as _;
    use solana_message::{Message, VersionedMessage};
    use solana_transaction::versioned::VersionedTransaction;

    let mut svm = LiteSVM::new();
    svm.add_program(
        bwc::id(),
        include_bytes!("../../../target/deploy/bwc.so"),
    )
    .unwrap();

    let owner = Keypair::new();
    let matcher = Keypair::new();
    let shared_wallet = Keypair::new().pubkey();
    svm.airdrop(&owner.pubkey(), 10_000_000_000).unwrap();

    // Valid mints — the failure must come from ops_wallet == agent_wallet.
    let bwc_mint = CreateMint::new(&mut svm, &owner)
        .decimals(8)
        .send()
        .unwrap();
    let usdt_mint = CreateMint::new(&mut svm, &owner)
        .decimals(6)
        .send()
        .unwrap();

    let config = pda(&[CONFIG_SEED]);
    let revenue_vault = pda(&[REVENUE_VAULT_SEED]);
    let agent_reserve = pda(&[AGENT_RESERVE_SEED]);
    let agent_dividend = pda(&[AGENT_DIVIDEND_SEED]);

    let ix = Instruction {
        program_id: bwc::id(),
        accounts: bwc::accounts::Initialize {
            payer: owner.pubkey(),
            config,
            bwc_mint,
            usdt_mint,
            revenue_vault,
            agent_reserve,
            agent_dividend,
            system_program: anchor_lang::system_program::ID,
            token_program: TOKEN_ID,
        }
        .to_account_metas(None),
        data: bwc::instruction::Initialize {
            args: InitArgs {
                matcher: matcher.pubkey(),
                ops_wallet: shared_wallet,
                agent_wallet: shared_wallet, // same as ops → DuplicateWallet
            },
        }
        .data(),
    };

    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&owner.pubkey()), &blockhash);
    let tx =
        VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[&owner]).unwrap();
    let result = svm.send_transaction(tx);
    assert_err(result, "DuplicateWallet");
}

#[test]
fn initialize_sets_agent_defaults_and_vaults() {
    use bwc::state::Config;
    let env = Env::new();
    let cfg: Config = env.account(&env.config);
    assert_eq!(cfg.top_agent, env.owner.pubkey()); // defaults to owner
    assert_eq!(cfg.acc_usdt_per_bwc, 0);
    assert_eq!(cfg.total_agent_bwc, 0);
    assert_eq!(cfg.dividend_carry, 0);
    // both program vaults exist and are empty
    assert!(env.account_exists(&env.agent_reserve));
    assert!(env.account_exists(&env.agent_dividend));
    assert_eq!(env.token_balance(&env.agent_reserve), 0);
    assert_eq!(env.token_balance(&env.agent_dividend), 0);
}
