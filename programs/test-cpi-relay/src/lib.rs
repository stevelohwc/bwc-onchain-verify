use anchor_lang::prelude::*;
use anchor_lang::solana_program::instruction::{AccountMeta, Instruction};
use anchor_lang::solana_program::program::invoke_signed;

declare_id!("Boxbkj1RicNnaijhtwznDGpK4rbcPWBBu4rUgKkRRZxu");

pub const TRADING_AUTHORITY_SEED: &[u8] = b"trading_authority";

#[program]
pub mod test_cpi_relay {
    use super::*;

    /// Relays an arbitrary instruction to `target_program`, signing with
    /// this program's own `[TRADING_AUTHORITY_SEED]` PDA and forwarding
    /// every account in `ctx.remaining_accounts` (in order, after the PDA
    /// itself as account 0) as the target instruction's account list.
    /// TEST-ONLY — see the crate-level doc comment in Cargo.toml.
    pub fn relay<'info>(
        ctx: Context<'info, Relay<'info>>,
        target_program: Pubkey,
        instruction_data: Vec<u8>,
    ) -> Result<()> {
        let (gate_pda, bump) = Pubkey::find_program_address(&[TRADING_AUTHORITY_SEED], &crate::ID);
        require_keys_eq!(gate_pda, ctx.accounts.gate.key());
        require_keys_eq!(target_program, ctx.accounts.target_program.key());

        let mut account_metas = vec![AccountMeta::new_readonly(gate_pda, true)];
        // `target_program`'s own AccountInfo is deliberately NOT added to
        // `account_metas` — it isn't part of the target instruction's own
        // account list. It only needs to be present in `account_infos` so
        // the runtime's CPI validation can resolve the callee executable
        // (`invoke`/`invoke_signed` require the callee program account to
        // appear among the *caller's* instruction accounts, not just as
        // `ix.program_id`); omitting it here previously made every relayed
        // call fail closed with "Unknown program" UNLESS the target
        // instruction's own accounts happened to already include the target
        // program's id incidentally (e.g. Anchor's `Option::None` sentinel).
        let mut account_infos = vec![ctx.accounts.gate.to_account_info(), ctx.accounts.target_program.to_account_info()];
        for ai in ctx.remaining_accounts.iter() {
            account_metas.push(AccountMeta {
                pubkey: *ai.key,
                is_signer: false,
                is_writable: ai.is_writable,
            });
            account_infos.push(ai.clone());
        }

        let ix = Instruction { program_id: target_program, accounts: account_metas, data: instruction_data };
        invoke_signed(&ix, &account_infos, &[&[TRADING_AUTHORITY_SEED, &[bump]]])?;
        Ok(())
    }
}

#[derive(Accounts)]
pub struct Relay<'info> {
    /// This relay's own PDA. Included so the runtime hands us its
    /// `AccountInfo` (required by `invoke_signed`'s account list) — it is
    /// NOT a real top-level `Signer` (no keypair can sign for a PDA);
    /// `invoke_signed` below is what grants it signer status, for the
    /// nested CPI only, using the seeds this program owns.
    /// CHECK: address is independently re-derived and checked in the handler.
    pub gate: UncheckedAccount<'info>,

    /// The program being relayed into. Present so its `AccountInfo` (the
    /// executable account) is available for `invoke_signed`'s CPI
    /// validation; independently re-checked against the `target_program`
    /// instruction argument in the handler so a caller can't relay into a
    /// different program than the one whose id it declared.
    /// CHECK: address is independently re-derived and checked in the handler.
    pub target_program: UncheckedAccount<'info>,
}
