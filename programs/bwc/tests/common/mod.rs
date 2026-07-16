//! Shared LiteSVM test harness for the bwc program.

use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::{AccountDeserialize, InstructionData, ToAccountMetas};
use bwc::constants::*;
use bwc::instructions::InitArgs;
use litesvm::types::{FailedTransactionMetadata, TransactionMetadata};
use litesvm::LiteSVM;
use litesvm_token::spl_token::state::{Account as SplAccount, Mint as SplMint};
use litesvm_token::{
    get_spl_account, CreateAssociatedTokenAccount, CreateMint, MintTo, TOKEN_ID,
};
use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
use solana_pubkey::Pubkey;
use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;

pub const ONE: u64 = 1_000_000; // 1.0 USDT in 6dp (alias; bwc::constants::USDT_ONE is the same)

pub struct Env {
    pub svm: LiteSVM,
    pub owner: Keypair,
    pub matcher: Keypair,
    pub seller: Keypair,
    pub buyer: Keypair,
    pub ops: Pubkey,
    pub agent: Pubkey,
    pub usdt_mint: Pubkey,
    pub config: Pubkey,
    pub bwc_mint: Pubkey,
    pub revenue_vault: Pubkey,
    pub agent_reserve: Pubkey,
    pub agent_dividend: Pubkey,
    // pre-created ATAs
    pub ops_usdt: Pubkey,
    pub agent_usdt: Pubkey,
    pub seller_bwc: Pubkey,
    pub seller_usdt: Pubkey,
    pub buyer_bwc: Pubkey,
    pub buyer_usdt: Pubkey,
}

pub fn pda(seeds: &[&[u8]]) -> Pubkey {
    Pubkey::find_program_address(seeds, &bwc::id()).0
}

impl Env {
    /// Boot LiteSVM, deploy the program, create the USDT mock mint and external
    /// 8dp BWC mint, fund actors, and run `initialize`.
    pub fn new() -> Self {
        let mut svm = LiteSVM::new();
        svm.add_program(
            bwc::id(),
            include_bytes!("../../../../target/deploy/bwc.so"),
        )
        .unwrap();

        let owner = Keypair::new();
        let matcher = Keypair::new();
        let seller = Keypair::new();
        let buyer = Keypair::new();
        let ops = Keypair::new().pubkey();
        let agent = Keypair::new().pubkey();
        for kp in [&owner, &matcher, &seller, &buyer] {
            svm.airdrop(&kp.pubkey(), 10_000_000_000).unwrap();
        }

        let usdt_mint = CreateMint::new(&mut svm, &owner)
            .decimals(6)
            .send()
            .unwrap();
        let bwc_mint = CreateMint::new(&mut svm, &owner)
            .decimals(8)
            .send()
            .unwrap();

        let config = pda(&[CONFIG_SEED]);
        let revenue_vault = pda(&[REVENUE_VAULT_SEED]);
        let agent_reserve = pda(&[AGENT_RESERVE_SEED]);
        let agent_dividend = pda(&[AGENT_DIVIDEND_SEED]);

        let mut env = Env {
            svm,
            owner,
            matcher,
            seller,
            buyer,
            ops,
            agent,
            usdt_mint,
            config,
            bwc_mint,
            revenue_vault,
            agent_reserve,
            agent_dividend,
            ops_usdt: Pubkey::default(),
            agent_usdt: Pubkey::default(),
            seller_bwc: Pubkey::default(),
            seller_usdt: Pubkey::default(),
            buyer_bwc: Pubkey::default(),
            buyer_usdt: Pubkey::default(),
        };

        env.initialize().expect("initialize failed");

        env.ops_usdt = env.create_ata(&env.usdt_mint.clone(), &ops);
        env.agent_usdt = env.create_ata(&env.usdt_mint.clone(), &agent);
        let (sk, bk) = (env.seller.pubkey(), env.buyer.pubkey());
        env.seller_bwc = env.create_ata(&env.bwc_mint.clone(), &sk);
        env.seller_usdt = env.create_ata(&env.usdt_mint.clone(), &sk);
        env.buyer_bwc = env.create_ata(&env.bwc_mint.clone(), &bk);
        env.buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &bk);
        env
    }

    fn initialize(&mut self) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::Initialize {
                payer: self.owner.pubkey(),
                config: self.config,
                bwc_mint: self.bwc_mint,
                usdt_mint: self.usdt_mint,
                revenue_vault: self.revenue_vault,
                agent_reserve: self.agent_reserve,
                agent_dividend: self.agent_dividend,
                system_program: anchor_lang::system_program::ID,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::Initialize {
                args: InitArgs {
                    matcher: self.matcher.pubkey(),
                    ops_wallet: self.ops,
                    agent_wallet: self.agent,
                },
            }
            .data(),
        };
        let owner = self.owner.insecure_clone();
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

    pub fn create_ata(&mut self, mint: &Pubkey, owner: &Pubkey) -> Pubkey {
        let payer = self.owner.insecure_clone();
        CreateAssociatedTokenAccount::new(&mut self.svm, &payer, mint)
            .owner(owner)
            .send()
            .unwrap()
    }

    pub fn mint_usdt(&mut self, to: &Pubkey, amount: u64) {
        let payer = self.owner.insecure_clone();
        MintTo::new(&mut self.svm, &payer, &self.usdt_mint.clone(), to, amount)
            .send()
            .unwrap();
    }

    pub fn mint_bwc(&mut self, to: &Pubkey, amount: u64) {
        let payer = self.owner.insecure_clone();
        MintTo::new(&mut self.svm, &payer, &self.bwc_mint.clone(), to, amount)
            .send()
            .unwrap();
    }

    pub fn token_balance(&self, addr: &Pubkey) -> u64 {
        get_spl_account::<SplAccount>(&self.svm, addr)
            .map(|a| a.amount)
            .unwrap_or(0)
    }

    pub fn bwc_supply(&self) -> u64 {
        get_spl_account::<SplMint>(&self.svm, &self.bwc_mint)
            .unwrap()
            .supply
    }

    pub fn account<T: AccountDeserialize>(&self, addr: &Pubkey) -> T {
        let data = self.svm.get_account(addr).unwrap().data;
        T::try_deserialize(&mut data.as_slice()).unwrap()
    }

    pub fn account_exists(&self, addr: &Pubkey) -> bool {
        self.svm
            .get_account(addr)
            .map(|a| a.lamports > 0 && !a.data.is_empty())
            .unwrap_or(false)
    }

    // ---- instruction builders -------------------------------------------

    pub fn vault_pda(&self, mint: &Pubkey, user: &Pubkey) -> Pubkey {
        pda(&[VAULT_SEED, mint.as_ref(), user.as_ref()])
    }

    pub fn lock(
        &mut self,
        user: &Keypair,
        mint: Pubkey,
        user_token: Pubkey,
        amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::LockTokens {
                user: user.pubkey(),
                config: self.config,
                mint,
                vault: self.vault_pda(&mint, &user.pubkey()),
                user_token,
                system_program: anchor_lang::system_program::ID,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::Lock { amount }.data(),
        };
        let payer = user.insecure_clone();
        self.send(&[ix], &payer, &[])
    }

    pub fn unlock(
        &mut self,
        user: &Keypair,
        mint: Pubkey,
        user_token: Pubkey,
        amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::UnlockTokens {
                user: user.pubkey(),
                config: self.config,
                vault: self.vault_pda(&mint, &user.pubkey()),
                user_token,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::Unlock { amount }.data(),
        };
        let payer = user.insecure_clone();
        self.send(&[ix], &payer, &[])
    }

    pub fn execute_trade(
        &mut self,
        signer: &Keypair,
        seller: Pubkey,
        buyer: Pubkey,
        bwc_amount: u64,
        price_6dp: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::ExecuteTrade {
                matcher: signer.pubkey(),
                config: self.config,
                bwc_mint: self.bwc_mint,
                usdt_mint: self.usdt_mint,
                seller,
                buyer,
                seller_bwc_vault: self.vault_pda(&self.bwc_mint, &seller),
                buyer_usdt_vault: self.vault_pda(&self.usdt_mint, &buyer),
                seller_usdt_vault: self.vault_pda(&self.usdt_mint, &seller),
                buyer_bwc_vault: self.vault_pda(&self.bwc_mint, &buyer),
                system_program: anchor_lang::system_program::ID,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::ExecuteTrade {
                bwc_amount,
                price_6dp,
            }
            .data(),
        };
        let payer = signer.insecure_clone();
        self.send(&[ix], &payer, &[])
    }

    pub fn deposit_revenue(
        &mut self,
        payer: &Keypair,
        payer_usdt: Pubkey,
        amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::DepositRevenue {
                payer: payer.pubkey(),
                config: self.config,
                revenue_vault: self.revenue_vault,
                payer_usdt,
                agent_dividend: self.agent_dividend,
                ops_usdt: self.ops_usdt,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::DepositRevenue { amount }.data(),
        };
        let kp = payer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn split_revenue(
        &mut self,
        signer: &Keypair,
        amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::SplitRevenue {
                authority: signer.pubkey(),
                config: self.config,
                revenue_vault: self.revenue_vault,
                agent_dividend: self.agent_dividend,
                ops_usdt: self.ops_usdt,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::SplitRevenue { amount }.data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn buyback_burn(
        &mut self,
        signer: &Keypair,
        seller: Pubkey,
        bwc_amount: u64,
        price_6dp: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::BuybackBurn {
                authority: signer.pubkey(),
                config: self.config,
                revenue_vault: self.revenue_vault,
                bwc_mint: self.bwc_mint,
                usdt_mint: self.usdt_mint,
                seller,
                seller_bwc_vault: self.vault_pda(&self.bwc_mint, &seller),
                seller_usdt_vault: self.vault_pda(&self.usdt_mint, &seller),
                system_program: anchor_lang::system_program::ID,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::BuybackBurn {
                bwc_amount,
                price_6dp,
            }
            .data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn set_config(
        &mut self,
        signer: &Keypair,
        args: bwc::instructions::SetConfigArgs,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::SetConfig {
                owner: signer.pubkey(),
                config: self.config,
            }
            .to_account_metas(None),
            data: bwc::instruction::SetConfig { args }.data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn admin_drain_revenue(
        &mut self,
        signer: &Keypair,
        destination: Pubkey,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::AdminDrainRevenue {
                owner: signer.pubkey(),
                config: self.config,
                revenue_vault: self.revenue_vault,
                destination,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::AdminDrainRevenue {}.data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn admin_drain_agent_dividend(
        &mut self,
        signer: &Keypair,
        destination: Pubkey,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::AdminDrainAgentDividend {
                owner: signer.pubkey(),
                config: self.config,
                agent_dividend: self.agent_dividend,
                destination,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::AdminDrainAgentDividend {}.data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn admin_sweep_reward_vault(
        &mut self,
        signer: &Keypair,
        agent: Pubkey,
        destination: Pubkey,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::AdminSweepRewardVault {
                owner: signer.pubkey(),
                config: self.config,
                agent,
                reward_vault: self.reward_vault_pda(&agent),
                destination,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::AdminSweepRewardVault {}.data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    /// Give `seller` BWC by minting the test mint directly to their ATA.
    pub fn give_seller_bwc(&mut self, bwc_amount: u64) {
        let seller_bwc = self.seller_bwc;
        self.mint_bwc(&seller_bwc, bwc_amount);
    }

    /// Fund the agent BWC reserve directly (test mint authority is `owner`).
    pub fn fund_reserve_direct(&mut self, bwc_amount: u64) {
        let reserve = self.agent_reserve;
        self.mint_bwc(&reserve, bwc_amount);
    }

    pub fn agent_pda(&self, authority: &Pubkey) -> Pubkey {
        pda(&[AGENT_SEED, authority.as_ref()])
    }
    pub fn referral_pda(&self, user: &Pubkey) -> Pubkey {
        pda(&[REFERRAL_SEED, user.as_ref()])
    }
    pub fn reward_vault_pda(&self, authority: &Pubkey) -> Pubkey {
        pda(&[AGENT_REWARD_SEED, authority.as_ref()])
    }

    pub fn pause(&mut self, paused: bool) {
        let owner = self.owner.insecure_clone();
        self.set_config(
            &owner,
            bwc::instructions::SetConfigArgs {
                matcher: None,
                ops_wallet: None,
                agent_wallet: None,
                trade_fee_bps: None,
                cancel_fee_bps: None,
                paused: Some(paused),
                top_agent: None,
            },
        )
        .expect("pause failed");
    }

    pub fn register_agent(
        &mut self,
        signer: &Keypair,
        agent_authority: Pubkey,
        upline: Option<Pubkey>,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::RegisterAgent {
                authority: signer.pubkey(),
                config: self.config,
                bwc_mint: self.bwc_mint,
                agent: self.agent_pda(&agent_authority),
                reward_vault: self.reward_vault_pda(&agent_authority),
                system_program: anchor_lang::system_program::ID,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::RegisterAgent {
                args: bwc::instructions::RegisterAgentArgs { agent_authority, upline },
            }
            .data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn set_referral(
        &mut self,
        signer: &Keypair,
        user: Pubkey,
        closer: Pubkey,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::SetReferral {
                authority: signer.pubkey(),
                config: self.config,
                closer_agent: self.agent_pda(&closer),
                referral: self.referral_pda(&user),
                system_program: anchor_lang::system_program::ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::SetReferral {
                args: bwc::instructions::SetReferralArgs { user, closer },
            }
            .data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn fund_reserve(
        &mut self,
        funder: &Keypair,
        funder_bwc: Pubkey,
        amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::FundReserve {
                funder: funder.pubkey(),
                config: self.config,
                agent_reserve: self.agent_reserve,
                funder_bwc,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::FundReserve { amount }.data(),
        };
        let kp = funder.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn set_top_agent(
        &mut self,
        owner: &Keypair,
        top_agent: Pubkey,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        self.set_config(
            owner,
            bwc::instructions::SetConfigArgs {
                matcher: None,
                ops_wallet: None,
                agent_wallet: None,
                trade_fee_bps: None,
                cancel_fee_bps: None,
                paused: None,
                top_agent: Some(top_agent),
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn user_deposit(
        &mut self,
        user_kp: &Keypair,
        user: Pubkey,
        closer: Pubkey,
        upline: Pubkey,
        user_usdt: Pubkey,
        amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::UserDeposit {
                user: user_kp.pubkey(),
                config: self.config,
                revenue_vault: self.revenue_vault,
                user_usdt,
                agent_dividend: self.agent_dividend,
                ops_usdt: self.ops_usdt,
                agent_reserve: self.agent_reserve,
                referral: self.referral_pda(&user),
                closer_agent: self.agent_pda(&closer),
                closer_reward_vault: self.reward_vault_pda(&closer),
                upline_agent: Some(self.agent_pda(&upline)),
                upline_reward_vault: Some(self.reward_vault_pda(&upline)),
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::UserDeposit { amount }.data(),
        };
        let kp = user_kp.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    /// Root closer: closer == upline, pass `None` for the upline accounts.
    pub fn user_deposit_root(
        &mut self,
        user_kp: &Keypair,
        user: Pubkey,
        root: Pubkey,
        user_usdt: Pubkey,
        amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::UserDeposit {
                user: user_kp.pubkey(),
                config: self.config,
                revenue_vault: self.revenue_vault,
                user_usdt,
                agent_dividend: self.agent_dividend,
                ops_usdt: self.ops_usdt,
                agent_reserve: self.agent_reserve,
                referral: self.referral_pda(&user),
                closer_agent: self.agent_pda(&root),
                closer_reward_vault: self.reward_vault_pda(&root),
                upline_agent: None,
                upline_reward_vault: None,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::UserDeposit { amount }.data(),
        };
        let kp = user_kp.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    #[allow(clippy::too_many_arguments)]
    pub fn buy_bwc(
        &mut self,
        buyer_kp: &Keypair,
        buyer: Pubkey,
        closer: Pubkey,
        upline: Pubkey,
        buyer_usdt: Pubkey,
        buyer_bwc: Pubkey,
        amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::BuyBwc {
                buyer: buyer_kp.pubkey(),
                config: self.config,
                revenue_vault: self.revenue_vault,
                buyer_usdt,
                bwc_mint: self.bwc_mint,
                buyer_bwc,
                agent_dividend: self.agent_dividend,
                ops_usdt: self.ops_usdt,
                agent_reserve: self.agent_reserve,
                referral: self.referral_pda(&buyer),
                closer_agent: self.agent_pda(&closer),
                closer_reward_vault: self.reward_vault_pda(&closer),
                upline_agent: Some(self.agent_pda(&upline)),
                upline_reward_vault: Some(self.reward_vault_pda(&upline)),
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::BuyBwc { amount }.data(),
        };
        let kp = buyer_kp.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    /// Root closer: closer == upline, pass `None` for the upline accounts.
    #[allow(clippy::too_many_arguments)]
    pub fn buy_bwc_root(
        &mut self,
        buyer_kp: &Keypair,
        buyer: Pubkey,
        root: Pubkey,
        buyer_usdt: Pubkey,
        buyer_bwc: Pubkey,
        amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::BuyBwc {
                buyer: buyer_kp.pubkey(),
                config: self.config,
                revenue_vault: self.revenue_vault,
                buyer_usdt,
                bwc_mint: self.bwc_mint,
                buyer_bwc,
                agent_dividend: self.agent_dividend,
                ops_usdt: self.ops_usdt,
                agent_reserve: self.agent_reserve,
                referral: self.referral_pda(&buyer),
                closer_agent: self.agent_pda(&root),
                closer_reward_vault: self.reward_vault_pda(&root),
                upline_agent: None,
                upline_reward_vault: None,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::BuyBwc { amount }.data(),
        };
        let kp = buyer_kp.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    /// Canonical USDT associated token account for an agent wallet.
    /// (`solana_pubkey` 3.x exposes no `pubkey!` macro, so the Associated Token
    /// Account program id is parsed from its base58 string with `from_str_const`.)
    pub fn agent_usdt_ata(&self, agent: &Pubkey) -> Pubkey {
        let ata_program =
            Pubkey::from_str_const("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL");
        Pubkey::find_program_address(
            &[agent.as_ref(), TOKEN_ID.as_ref(), self.usdt_mint.as_ref()],
            &ata_program,
        )
        .0
    }

    /// Get-or-create the agent's USDT ATA, returning its address (idempotent).
    fn ensure_agent_usdt(&mut self, agent: &Pubkey) -> Pubkey {
        let ata = self.agent_usdt_ata(agent);
        if !self.account_exists(&ata) {
            self.create_ata(&self.usdt_mint.clone(), agent);
        }
        ata
    }

    pub fn claim_dividend(
        &mut self,
        agent_kp: &Keypair,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let agent = agent_kp.pubkey();
        let agent_usdt = self.ensure_agent_usdt(&agent);
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::ClaimDividend {
                agent_authority: agent,
                config: self.config,
                agent: self.agent_pda(&agent),
                agent_dividend: self.agent_dividend,
                agent_usdt,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::ClaimDividend {}.data(),
        };
        let kp = agent_kp.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn sell_back(
        &mut self,
        agent_kp: &Keypair,
        bwc_amount: u64,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let agent = agent_kp.pubkey();
        let agent_usdt = self.ensure_agent_usdt(&agent);
        let ix = Instruction {
            program_id: bwc::id(),
            accounts: bwc::accounts::SellBack {
                agent_authority: agent,
                config: self.config,
                bwc_mint: self.bwc_mint,
                agent: self.agent_pda(&agent),
                reward_vault: self.reward_vault_pda(&agent),
                revenue_vault: self.revenue_vault,
                agent_usdt,
                token_program: TOKEN_ID,
            }
            .to_account_metas(None),
            data: bwc::instruction::SellBack { bwc_amount }.data(),
        };
        let kp = agent_kp.insecure_clone();
        self.send(&[ix], &kp, &[])
    }
}

/// Assert a failed tx's logs mention the expected anchor error name.
pub fn assert_err(res: Result<TransactionMetadata, FailedTransactionMetadata>, name: &str) {
    match res {
        Ok(_) => panic!("expected error {name}, but tx succeeded"),
        Err(meta) => {
            let logs = meta.meta.logs.join("\n");
            assert!(
                logs.contains(name),
                "expected error {name} in logs:\n{logs}"
            );
        }
    }
}
