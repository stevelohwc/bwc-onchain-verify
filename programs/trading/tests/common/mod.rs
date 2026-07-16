//! Shared LiteSVM test harness for the trading program. Loads `trading.so`
//! and `governance.so` — trading cross-program-reads governance's
//! `GovernanceConfig` for `paused`/`matcher`/`agent_bps`/`ops_bps`. There is
//! no more `agent` program to load or CPI into — see
//! docs/superpowers/specs/2026-07-04-remove-onchain-agent-design.md.

use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::{AccountDeserialize, InstructionData, ToAccountMetas};
use governance::constants::GOVERNANCE_CONFIG_SEED;
use governance::instructions::InitGovernanceArgs;
use litesvm::types::{FailedTransactionMetadata, TransactionMetadata};
use litesvm::LiteSVM;
use litesvm_token::spl_token::state::Account as SplAccount;
use litesvm_token::{get_spl_account, CreateAssociatedTokenAccountIdempotent, CreateMint, MintTo, TOKEN_ID};
use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
use solana_pubkey::Pubkey;
use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;
use trading::constants::{BUYBACK_VAULT_SEED, REVENUE_VAULT_SEED, TRADING_CONFIG_SEED, VAULT_SEED};

pub struct Env {
    pub svm: LiteSVM,
    pub owner: Keypair,
    pub matcher: Keypair,
    pub fund_wallet: Keypair,
    pub ops_wallet: Pubkey,
    pub commission_wallet: Pubkey,
    pub agent_bwc_treasury: Pubkey,
    /// Signing keypair behind `agent_bwc_treasury` — a plain wallet, not a
    /// program PDA (see TradingConfig's doc comment), so redeem_commission's
    /// burn needs this as a real signer, unlike every other use of
    /// agent_bwc_treasury elsewhere in this harness (buy_bwc/user_deposit
    /// only ever transfer INTO it, never need its signature).
    pub agent_bwc_treasury_keypair: Keypair,
    pub bwc_mint: Pubkey,
    pub usdt_mint: Pubkey,
    pub governance_config: Pubkey,
    pub trading_config: Pubkey,
    pub revenue_wallet: Pubkey,
    pub buyback_wallet: Pubkey,
}

pub fn governance_pda(seeds: &[&[u8]]) -> Pubkey {
    Pubkey::find_program_address(seeds, &governance::id()).0
}

pub fn trading_pda(seeds: &[&[u8]]) -> Pubkey {
    Pubkey::find_program_address(seeds, &trading::id()).0
}

impl Env {
    /// Boot LiteSVM, deploy `governance` and `trading`, initialize both.
    pub fn new() -> Self {
        let mut svm = LiteSVM::new();
        svm.add_program(governance::id(), include_bytes!("../../../../target/deploy/governance.so")).unwrap();
        svm.add_program(trading::id(), include_bytes!("../../../../target/deploy/trading.so")).unwrap();

        let owner = Keypair::new();
        let matcher = Keypair::new();
        let fund_wallet = Keypair::new();
        let ops_wallet = Keypair::new().pubkey();
        let commission_wallet = Keypair::new().pubkey();
        let agent_bwc_treasury_keypair = Keypair::new();
        let agent_bwc_treasury = agent_bwc_treasury_keypair.pubkey();
        for kp in [&owner, &matcher, &fund_wallet, &agent_bwc_treasury_keypair] {
            svm.airdrop(&kp.pubkey(), 10_000_000_000).unwrap();
        }

        let bwc_mint = CreateMint::new(&mut svm, &owner).decimals(8).send().unwrap();
        let usdt_mint = CreateMint::new(&mut svm, &owner).decimals(6).send().unwrap();

        let governance_config = governance_pda(&[GOVERNANCE_CONFIG_SEED]);
        let trading_config = trading_pda(&[TRADING_CONFIG_SEED]);
        let revenue_wallet = trading_pda(&[REVENUE_VAULT_SEED]);
        let buyback_wallet = trading_pda(&[BUYBACK_VAULT_SEED]);

        let mut env = Env {
            svm,
            owner,
            matcher,
            fund_wallet,
            ops_wallet,
            commission_wallet,
            agent_bwc_treasury,
            agent_bwc_treasury_keypair,
            bwc_mint,
            usdt_mint,
            governance_config,
            trading_config,
            revenue_wallet,
            buyback_wallet,
        };

        env.init_governance();
        env.init_trading();
        env
    }

    fn init_governance(&mut self) {
        let ix = Instruction {
            program_id: governance::id(),
            accounts: governance::accounts::InitializeGovernance {
                payer: self.owner.pubkey(),
                governance_config: self.governance_config,
                commission_schedule: governance_pda(&[governance::constants::COMMISSION_SCHEDULE_SEED]),
                system_program: anchor_lang::system_program::ID,
            }
            .to_account_metas(None),
            data: governance::instruction::InitializeGovernance {
                args: InitGovernanceArgs { matcher: self.matcher.pubkey(), top_agent: None },
            }
            .data(),
        };
        let owner = self.owner.insecure_clone();
        self.send(&[ix], &owner, &[]).expect("initialize_governance failed");
    }

    fn init_trading(&mut self) {
        let ix = Instruction {
            program_id: trading::id(),
            accounts: trading::accounts::InitializeTrading {
                payer: self.owner.pubkey(),
                trading_config: self.trading_config,
                bwc_mint: self.bwc_mint,
                usdt_mint: self.usdt_mint,
                revenue_wallet: self.revenue_wallet,
                buyback_wallet: self.buyback_wallet,
                system_program: anchor_lang::system_program::ID,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: trading::instruction::InitializeTrading {
                args: trading::instructions::InitTradingArgs {
                    fund_wallet: self.fund_wallet.pubkey(),
                    ops_wallet: self.ops_wallet,
                    commission_wallet: self.commission_wallet,
                    agent_bwc_treasury: self.agent_bwc_treasury,
                },
            }
            .data(),
        };
        let owner = self.owner.insecure_clone();
        self.send(&[ix], &owner, &[]).expect("initialize_trading failed");
    }

    pub fn pause(&mut self, paused: bool) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let owner = self.owner.insecure_clone();
        let ix = Instruction {
            program_id: governance::id(),
            accounts: governance::accounts::SetGovernanceConfig {
                owner: owner.pubkey(),
                governance_config: self.governance_config,
            }
            .to_account_metas(None),
            data: governance::instruction::SetGovernanceConfig {
                args: governance::instructions::SetGovernanceConfigArgs {
                    matcher: None,
                    top_agent: None,
                    paused: Some(paused),
                    trading_program: None,
                },
            }
            .data(),
        };
        self.send(&[ix], &owner, &[])
    }

    pub fn send(
        &mut self,
        ixs: &[Instruction],
        payer: &Keypair,
        extra_signers: &[&Keypair],
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let blockhash = self.svm.latest_blockhash();
        let msg = Message::new_with_blockhash(ixs, Some(&payer.pubkey()), &blockhash);
        let mut signers: Vec<&Keypair> = vec![payer];
        signers.extend_from_slice(extra_signers);
        let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &signers).unwrap();
        self.svm.send_transaction(tx)
    }

    pub fn account<T: AccountDeserialize>(&self, addr: &Pubkey) -> T {
        let data = self.svm.get_account(addr).unwrap().data;
        T::try_deserialize(&mut data.as_slice()).unwrap()
    }

    /// Idempotent: safe to call more than once for the same (mint, owner) —
    /// e.g. a test pre-creates the ATA to mint into it, then `lock()`'s own
    /// `create_ata` call for the same account must not fail. Expiring the
    /// blockhash first sidesteps LiteSVM's signature-dedup: two structurally
    /// identical create-ATA transactions signed by the same payer would
    /// otherwise share a signature and the second would be rejected as
    /// `AlreadyProcessed` even though the underlying instruction is a no-op.
    pub fn create_ata(&mut self, mint: &Pubkey, owner: &Pubkey) -> Pubkey {
        let payer = self.owner.insecure_clone();
        self.svm.expire_blockhash();
        CreateAssociatedTokenAccountIdempotent::new(&mut self.svm, &payer, mint).owner(owner).send().unwrap()
    }

    pub fn mint_bwc(&mut self, to: &Pubkey, amount: u64) {
        let payer = self.owner.insecure_clone();
        MintTo::new(&mut self.svm, &payer, &self.bwc_mint.clone(), to, amount).send().unwrap();
    }

    pub fn mint_usdt(&mut self, to: &Pubkey, amount: u64) {
        let payer = self.owner.insecure_clone();
        MintTo::new(&mut self.svm, &payer, &self.usdt_mint.clone(), to, amount).send().unwrap();
    }

    pub fn token_balance(&self, addr: &Pubkey) -> u64 {
        get_spl_account::<SplAccount>(&self.svm, addr).map(|a| a.amount).unwrap_or(0)
    }

    pub fn set_revenue_split(
        &mut self,
        signer: &Keypair,
        buyback_bps: u16,
        agent_bps: u16,
        ops_bps: u16,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: governance::id(),
            accounts: governance::accounts::SetRevenueSplit {
                owner: signer.pubkey(),
                governance_config: self.governance_config,
            }
            .to_account_metas(None),
            data: governance::instruction::SetRevenueSplit {
                args: governance::instructions::SetRevenueSplitArgs { buyback_bps, agent_bps, ops_bps },
            }
            .data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn set_commission_schedule(
        &mut self,
        signer: &Keypair,
        bps: Vec<u16>,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: governance::id(),
            accounts: governance::accounts::SetCommissionSchedule {
                authority: signer.pubkey(),
                governance_config: self.governance_config,
                commission_schedule: governance_pda(&[governance::constants::COMMISSION_SCHEDULE_SEED]),
                system_program: anchor_lang::system_program::ID,
            }
            .to_account_metas(None),
            data: governance::instruction::SetCommissionSchedule {
                args: governance::instructions::SetCommissionScheduleArgs { bps },
            }
            .data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn locked_vault_pda(&self, mint: &Pubkey, user: &Pubkey) -> Pubkey {
        trading_pda(&[VAULT_SEED, mint.as_ref(), user.as_ref()])
    }
    pub fn bwc_sale_pool_pda(&self) -> Pubkey {
        trading_pda(&[trading::constants::BWC_SALE_POOL_SEED])
    }
    pub fn commission_bwc_pool_pda(&self) -> Pubkey {
        trading_pda(&[trading::constants::COMMISSION_BWC_POOL_SEED])
    }
    // do_split's two fixed destinations: the 20%/10% agent+ops tranches
    // physically leave revenue_wallet to these ATAs every split; the 70%
    // buyback tranche stays behind as an earmark, so it needs no ATA here.
    pub fn ops_usdt_ata(&self) -> Pubkey {
        anchor_spl::associated_token::get_associated_token_address(&self.ops_wallet, &self.usdt_mint)
    }
    pub fn commission_usdt_ata(&self) -> Pubkey {
        anchor_spl::associated_token::get_associated_token_address(&self.commission_wallet, &self.usdt_mint)
    }
    pub fn agent_bwc_treasury_ata(&self) -> Pubkey {
        anchor_spl::associated_token::get_associated_token_address(&self.agent_bwc_treasury, &self.bwc_mint)
    }

    pub fn fund_wallet_ata(&self) -> Pubkey {
        anchor_spl::associated_token::get_associated_token_address(&self.fund_wallet.pubkey(), &self.usdt_mint)
    }

    /// Create Fund Treasury's own USDT ATA — buy_bwc/user_deposit require
    /// this to already exist, same precondition as ensure_agent_bwc_treasury_ata.
    pub fn ensure_fund_wallet_ata(&mut self) -> Pubkey {
        let fund_wallet = self.fund_wallet.pubkey();
        let usdt_mint = self.usdt_mint;
        self.create_ata(&usdt_mint, &fund_wallet)
    }

    pub fn lock(
        &mut self,
        user: &Keypair,
        mint: Pubkey,
        amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let user_token = self.create_ata(&mint, &user.pubkey());
        let ix = Instruction {
            program_id: trading::id(),
            accounts: trading::accounts::LockTokens {
                user: user.pubkey(),
                governance_config: self.governance_config,
                trading_config: self.trading_config,
                mint,
                vault: self.locked_vault_pda(&mint, &user.pubkey()),
                user_token,
                system_program: anchor_lang::system_program::ID,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: trading::instruction::Lock { amount }.data(),
        };
        let kp = user.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn unlock(
        &mut self,
        user: &Keypair,
        mint: Pubkey,
        amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: trading::id(),
            accounts: trading::accounts::UnlockTokens {
                user: user.pubkey(),
                trading_config: self.trading_config,
                vault: self.locked_vault_pda(&mint, &user.pubkey()),
                user_token: anchor_spl::associated_token::get_associated_token_address(&user.pubkey(), &mint),
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: trading::instruction::Unlock { amount }.data(),
        };
        let kp = user.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn user_deposit(
        &mut self,
        user: &Keypair,
        amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let user_usdt = anchor_spl::associated_token::get_associated_token_address(&user.pubkey(), &self.usdt_mint);
        let accounts = trading::accounts::UserDeposit {
            user: user.pubkey(),
            governance_config: self.governance_config,
            commission_schedule: governance_pda(&[governance::constants::COMMISSION_SCHEDULE_SEED]),
            trading_config: self.trading_config,
            fund_wallet_ata: self.fund_wallet_ata(),
            user_usdt,
            commission_bwc_pool: self.commission_bwc_pool_pda(),
            agent_bwc_treasury_ata: self.agent_bwc_treasury_ata(),
            bwc_mint: self.bwc_mint,
            token_program: TOKEN_ID,
        }
        .to_account_metas(None);

        let ix = Instruction {
            program_id: trading::id(),
            accounts,
            data: trading::instruction::UserDeposit { amount }.data(),
        };
        let kp = user.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    /// Create both the ops-wallet and commission-wallet USDT ATAs
    /// (`user_deposit`'s/`buy_bwc`'s auto-split requires both to already
    /// exist). Named for the ATA it returns (ops's) since that's what every
    /// call site actually uses the return value for; the commission ATA is
    /// created as an unconditional side effect, not optional.
    pub fn ensure_split_atas(&mut self) -> Pubkey {
        let ops_wallet = self.ops_wallet;
        let commission_wallet = self.commission_wallet;
        let usdt_mint = self.usdt_mint;
        self.create_ata(&usdt_mint, &commission_wallet);
        self.create_ata(&usdt_mint, &ops_wallet)
    }

    pub fn execute_trade(
        &mut self,
        seller: Pubkey,
        buyer: Pubkey,
        bwc_amount: u64,
        price_6dp: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let bwc_mint = self.bwc_mint;
        let usdt_mint = self.usdt_mint;
        let accounts = trading::accounts::ExecuteTrade {
            matcher: self.matcher.pubkey(),
            governance_config: self.governance_config,
            trading_config: self.trading_config,
            bwc_mint,
            usdt_mint,
            seller,
            buyer,
            seller_bwc_vault: self.locked_vault_pda(&bwc_mint, &seller),
            buyer_usdt_vault: self.locked_vault_pda(&usdt_mint, &buyer),
            seller_usdt_ata: self.seller_usdt_ata(&seller),
            buyer_bwc_ata: self.buyer_bwc_ata(&buyer),
            system_program: anchor_lang::system_program::ID,
            token_program: TOKEN_ID,
            associated_token_program: anchor_spl::associated_token::ID,
        }
        .to_account_metas(None);

        let ix = Instruction {
            program_id: trading::id(),
            accounts,
            data: trading::instruction::ExecuteTrade { bwc_amount, price_6dp }.data(),
        };
        let matcher = self.matcher.insecure_clone();
        self.send(&[ix], &matcher, &[])
    }

    pub fn buyback_burn(
        &mut self,
        seller: Pubkey,
        bwc_amount: u64,
        price_6dp: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let bwc_mint = self.bwc_mint;
        let usdt_mint = self.usdt_mint;
        let accounts = trading::accounts::BuybackBurn {
            authority: self.matcher.pubkey(),
            governance_config: self.governance_config,
            trading_config: self.trading_config,
            buyback_wallet: self.buyback_wallet,
            bwc_mint,
            usdt_mint,
            seller,
            seller_bwc_vault: self.locked_vault_pda(&bwc_mint, &seller),
            seller_usdt_ata: self.seller_usdt_ata(&seller),
            system_program: anchor_lang::system_program::ID,
            token_program: TOKEN_ID,
            associated_token_program: anchor_spl::associated_token::ID,
        }
        .to_account_metas(None);

        let ix = Instruction {
            program_id: trading::id(),
            accounts,
            data: trading::instruction::BuybackBurn { bwc_amount, price_6dp }.data(),
        };
        let matcher = self.matcher.insecure_clone();
        self.send(&[ix], &matcher, &[])
    }

    pub fn seller_usdt_ata(&self, seller: &Pubkey) -> Pubkey {
        anchor_spl::associated_token::get_associated_token_address(seller, &self.usdt_mint)
    }

    pub fn buyer_bwc_ata(&self, buyer: &Pubkey) -> Pubkey {
        anchor_spl::associated_token::get_associated_token_address(buyer, &self.bwc_mint)
    }

    /// Atomically burns `bwc_amount` from the Agent BWC Treasury's own ATA
    /// and pays `agent` the $1-peg USDT cost from `revenue_wallet`, straight
    /// into their own wallet ATA (created if missing). Signed by the
    /// treasury keypair — the only signer this instruction accepts.
    pub fn redeem_commission(
        &mut self,
        agent: Pubkey,
        bwc_amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let bwc_mint = self.bwc_mint;
        let usdt_mint = self.usdt_mint;
        let accounts = trading::accounts::RedeemCommission {
            treasury: self.agent_bwc_treasury_keypair.pubkey(),
            governance_config: self.governance_config,
            trading_config: self.trading_config,
            buyback_wallet: self.buyback_wallet,
            bwc_mint,
            usdt_mint,
            agent,
            treasury_bwc_ata: self.agent_bwc_treasury_ata(),
            agent_usdt_ata: anchor_spl::associated_token::get_associated_token_address(&agent, &usdt_mint),
            system_program: anchor_lang::system_program::ID,
            token_program: TOKEN_ID,
            associated_token_program: anchor_spl::associated_token::ID,
        }
        .to_account_metas(None);

        let ix = Instruction {
            program_id: trading::id(),
            accounts,
            data: trading::instruction::RedeemCommission { bwc_amount }.data(),
        };
        let treasury = self.agent_bwc_treasury_keypair.insecure_clone();
        self.send(&[ix], &treasury, &[])
    }

    pub fn agent_usdt_ata(&self, agent: &Pubkey) -> Pubkey {
        anchor_spl::associated_token::get_associated_token_address(agent, &self.usdt_mint)
    }

    /// Push `revenue_wallet` past $400K so a real `do_split` moves the
    /// default governed 70% into `buyback_wallet`.
    ///
    /// Since Task 5/6's redesign, `user_deposit` only moves USDT into
    /// `fund_wallet` (it no longer auto-passes-through into `revenue_wallet`
    /// or auto-splits) — an explicit `admin_release_fund_treasury` call is
    /// what now sweeps `fund_wallet` into `revenue_wallet` and runs the
    /// auto-split loop. This helper does both steps so callers that only
    /// care about the end state (a funded `buyback_budget`) don't need to
    /// know about the intermediate fund_wallet stop. It also covers the
    /// commission-backing preconditions `user_deposit` now requires
    /// (commission BWC pool + Agent BWC Treasury ATA), funding the pool
    /// generously so the deposit itself never fails on
    /// `InsufficientCommissionPoolBalance`.
    pub fn seed_buyback_budget(&mut self, payer: &Keypair) {
        self.ensure_agent_bwc_treasury_ata();
        self.ensure_fund_wallet_ata();
        if self.svm.get_account(&self.commission_bwc_pool_pda()).is_none() {
            let owner = self.owner.insecure_clone();
            self.init_commission_bwc_pool(&owner).expect("init_commission_bwc_pool for seed_buyback_budget");
        }
        self.fund_commission_bwc_pool_direct(1_000_000 * 100_000_000);

        self.svm.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();
        let usdt_mint = self.usdt_mint;
        let payer_usdt = self.create_ata(&usdt_mint, &payer.pubkey());
        self.mint_usdt(&payer_usdt, trading::constants::BUYBACK_THRESHOLD);
        self.user_deposit(payer, trading::constants::BUYBACK_THRESHOLD).expect("seed deposit");

        let owner = self.owner.insecure_clone();
        self.admin_release_fund_treasury(&owner).expect("seed release");
    }

    pub fn set_trading_config(
        &mut self,
        signer: &Keypair,
        trade_fee_bps: Option<u16>,
        cancel_fee_bps: Option<u16>,
        fund_wallet: Option<Pubkey>,
        ops_wallet: Option<Pubkey>,
        commission_wallet: Option<Pubkey>,
        agent_bwc_treasury: Option<Pubkey>,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: trading::id(),
            accounts: trading::accounts::SetTradingConfig {
                owner: signer.pubkey(),
                governance_config: self.governance_config,
                trading_config: self.trading_config,
            }
            .to_account_metas(None),
            data: trading::instruction::SetTradingConfig {
                args: trading::instructions::SetTradingConfigArgs {
                    trade_fee_bps,
                    cancel_fee_bps,
                    fund_wallet,
                    ops_wallet,
                    commission_wallet,
                    agent_bwc_treasury,
                },
            }
            .data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn init_bwc_sale_pool(
        &mut self,
        signer: &Keypair,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: trading::id(),
            accounts: trading::accounts::InitBwcSalePool {
                owner: signer.pubkey(),
                governance_config: self.governance_config,
                trading_config: self.trading_config,
                bwc_mint: self.bwc_mint,
                bwc_sale_pool: self.bwc_sale_pool_pda(),
                system_program: anchor_lang::system_program::ID,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: trading::instruction::InitBwcSalePool {}.data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn buy_bwc(
        &mut self,
        buyer: &Keypair,
        usdt_amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let usdt = self.usdt_mint;
        let bwc = self.bwc_mint;
        let buyer_usdt = anchor_spl::associated_token::get_associated_token_address(&buyer.pubkey(), &usdt);
        let buyer_bwc = anchor_spl::associated_token::get_associated_token_address(&buyer.pubkey(), &bwc);
        let accounts = trading::accounts::BuyBwc {
            buyer: buyer.pubkey(),
            governance_config: self.governance_config,
            commission_schedule: governance_pda(&[governance::constants::COMMISSION_SCHEDULE_SEED]),
            trading_config: self.trading_config,
            fund_wallet_ata: self.fund_wallet_ata(),
            buyer_usdt,
            commission_bwc_pool: self.commission_bwc_pool_pda(),
            agent_bwc_treasury_ata: self.agent_bwc_treasury_ata(),
            bwc_sale_pool: self.bwc_sale_pool_pda(),
            buyer_bwc,
            bwc_mint: self.bwc_mint,
            system_program: anchor_lang::system_program::ID,
            token_program: TOKEN_ID,
            associated_token_program: anchor_spl::associated_token::ID,
        }
        .to_account_metas(None);

        let ix = Instruction {
            program_id: trading::id(),
            accounts,
            data: trading::instruction::BuyBwc { usdt_amount }.data(),
        };
        let kp = buyer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    /// Fund the BWC sale pool directly (test mint authority is `owner`).
    pub fn fund_sale_pool_direct(&mut self, bwc_amount: u64) {
        let pool = self.bwc_sale_pool_pda();
        self.mint_bwc(&pool, bwc_amount);
    }

    /// Fund the commission BWC pool directly (test mint authority is `owner`).
    pub fn fund_commission_bwc_pool_direct(&mut self, bwc_amount: u64) {
        let pool = self.commission_bwc_pool_pda();
        self.mint_bwc(&pool, bwc_amount);
    }

    /// Fund Fund Treasury's own USDT ATA directly (test mint authority is `owner`).
    pub fn fund_fund_wallet_direct(&mut self, usdt_amount: u64) {
        let ata = self.fund_wallet_ata();
        self.mint_usdt(&ata, usdt_amount);
    }

    /// Create the Agent BWC Treasury's own BWC ATA — buy_bwc/user_deposit
    /// require this to already exist, same precondition as ensure_split_atas.
    pub fn ensure_agent_bwc_treasury_ata(&mut self) -> Pubkey {
        let treasury = self.agent_bwc_treasury;
        let mint = self.bwc_mint;
        self.create_ata(&mint, &treasury)
    }

    pub fn init_commission_bwc_pool(
        &mut self,
        signer: &Keypair,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: trading::id(),
            accounts: trading::accounts::InitCommissionBwcPool {
                owner: signer.pubkey(),
                governance_config: self.governance_config,
                trading_config: self.trading_config,
                bwc_mint: self.bwc_mint,
                commission_bwc_pool: self.commission_bwc_pool_pda(),
                system_program: anchor_lang::system_program::ID,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: trading::instruction::InitCommissionBwcPool {}.data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn deposit_revenue(
        &mut self,
        depositor: &Keypair,
        amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let depositor_usdt =
            anchor_spl::associated_token::get_associated_token_address(&depositor.pubkey(), &self.usdt_mint);
        let accounts = trading::accounts::DepositRevenue {
            depositor: depositor.pubkey(),
            governance_config: self.governance_config,
            trading_config: self.trading_config,
            depositor_usdt,
            revenue_wallet: self.revenue_wallet,
            buyback_wallet: self.buyback_wallet,
            ops_usdt: self.ops_usdt_ata(),
            commission_usdt: self.commission_usdt_ata(),
            token_program: TOKEN_ID,
        }
        .to_account_metas(None);

        let ix = Instruction {
            program_id: trading::id(),
            accounts,
            data: trading::instruction::DepositRevenue { amount }.data(),
        };
        let kp = depositor.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn admin_release_fund_treasury(
        &mut self,
        signer: &Keypair,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: trading::id(),
            accounts: trading::accounts::AdminReleaseFundTreasury {
                owner: signer.pubkey(),
                governance_config: self.governance_config,
                trading_config: self.trading_config,
                fund_wallet_authority: self.fund_wallet.pubkey(),
                fund_wallet_ata: self.fund_wallet_ata(),
                revenue_wallet: self.revenue_wallet,
                buyback_wallet: self.buyback_wallet,
                ops_usdt: self.ops_usdt_ata(),
                commission_usdt: self.commission_usdt_ata(),
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: trading::instruction::AdminReleaseFundTreasury {}.data(),
        };
        let owner_kp = signer.insecure_clone();
        let fund_wallet_kp = self.fund_wallet.insecure_clone();
        self.send(&[ix], &owner_kp, &[&fund_wallet_kp])
    }

    pub fn admin_drain_revenue(
        &mut self,
        signer: &Keypair,
        destination: Pubkey,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: trading::id(),
            accounts: trading::accounts::AdminDrainRevenue {
                owner: signer.pubkey(),
                governance_config: self.governance_config,
                trading_config: self.trading_config,
                revenue_wallet: self.revenue_wallet,
                destination,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: trading::instruction::AdminDrainRevenue {}.data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn migrate_buyback_balance(
        &mut self,
        signer: &Keypair,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: trading::id(),
            accounts: trading::accounts::MigrateBuybackBalance {
                owner: signer.pubkey(),
                governance_config: self.governance_config,
                trading_config: self.trading_config,
                revenue_wallet: self.revenue_wallet,
                usdt_mint: self.usdt_mint,
                buyback_wallet: self.buyback_wallet,
                system_program: anchor_lang::system_program::ID,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: trading::instruction::MigrateBuybackBalance {}.data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }
}

/// Assert a failed tx's logs mention the expected anchor error name.
pub fn assert_err(res: Result<TransactionMetadata, FailedTransactionMetadata>, name: &str) {
    match res {
        Ok(_) => panic!("expected error {name}, but tx succeeded"),
        Err(meta) => {
            let logs = meta.meta.logs.join("\n");
            assert!(logs.contains(name), "expected error {name} in logs:\n{logs}");
        }
    }
}
