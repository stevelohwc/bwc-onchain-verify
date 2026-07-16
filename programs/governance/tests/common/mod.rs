//! Shared LiteSVM test harness for the governance program.

use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::{AccountDeserialize, InstructionData, ToAccountMetas};
use governance::constants::*;
use governance::instructions::InitGovernanceArgs;
use litesvm::types::{FailedTransactionMetadata, TransactionMetadata};
use litesvm::LiteSVM;
use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
use solana_pubkey::Pubkey;
use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;

pub struct Env {
    pub svm: LiteSVM,
    pub owner: Keypair,
    pub matcher: Keypair,
    pub governance_config: Pubkey,
    pub commission_schedule: Pubkey,
}

pub fn pda(seeds: &[&[u8]]) -> Pubkey {
    Pubkey::find_program_address(seeds, &governance::id()).0
}

impl Env {
    /// Boot LiteSVM, deploy the program, fund `owner`/`matcher`, and run `initialize_governance`.
    pub fn new() -> Self {
        let mut svm = LiteSVM::new();
        svm.add_program(
            governance::id(),
            include_bytes!("../../../../target/deploy/governance.so"),
        )
        .unwrap();

        let owner = Keypair::new();
        let matcher = Keypair::new();
        svm.airdrop(&owner.pubkey(), 10_000_000_000).unwrap();
        svm.airdrop(&matcher.pubkey(), 10_000_000_000).unwrap();

        let governance_config = pda(&[GOVERNANCE_CONFIG_SEED]);
        let commission_schedule = pda(&[COMMISSION_SCHEDULE_SEED]);

        let mut env = Env { svm, owner, matcher, governance_config, commission_schedule };
        env.initialize().expect("initialize_governance failed");
        env
    }

    fn initialize(&mut self) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: governance::id(),
            accounts: governance::accounts::InitializeGovernance {
                payer: self.owner.pubkey(),
                governance_config: self.governance_config,
                commission_schedule: self.commission_schedule,
                system_program: anchor_lang::system_program::ID,
            }
            .to_account_metas(None),
            data: governance::instruction::InitializeGovernance {
                args: InitGovernanceArgs { matcher: self.matcher.pubkey(), top_agent: None },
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

    pub fn account<T: AccountDeserialize>(&self, addr: &Pubkey) -> T {
        let data = self.svm.get_account(addr).unwrap().data;
        T::try_deserialize(&mut data.as_slice()).unwrap()
    }

    pub fn set_owner(
        &mut self,
        signer: &Keypair,
        new_owner: Pubkey,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: governance::id(),
            accounts: governance::accounts::SetOwner {
                owner: signer.pubkey(),
                governance_config: self.governance_config,
            }
            .to_account_metas(None),
            data: governance::instruction::SetOwner { new_owner }.data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn set_governance_config(
        &mut self,
        signer: &Keypair,
        args: governance::instructions::SetGovernanceConfigArgs,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: governance::id(),
            accounts: governance::accounts::SetGovernanceConfig {
                owner: signer.pubkey(),
                governance_config: self.governance_config,
            }
            .to_account_metas(None),
            data: governance::instruction::SetGovernanceConfig { args }.data(),
        };
        let kp = signer.insecure_clone();
        self.send(&[ix], &kp, &[])
    }

    pub fn set_revenue_split(
        &mut self,
        signer: &Keypair,
        args: governance::instructions::SetRevenueSplitArgs,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let ix = Instruction {
            program_id: governance::id(),
            accounts: governance::accounts::SetRevenueSplit {
                owner: signer.pubkey(),
                governance_config: self.governance_config,
            }
            .to_account_metas(None),
            data: governance::instruction::SetRevenueSplit { args }.data(),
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
                commission_schedule: self.commission_schedule,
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
