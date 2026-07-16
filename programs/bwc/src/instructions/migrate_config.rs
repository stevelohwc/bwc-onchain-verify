use anchor_lang::prelude::*;
use anchor_lang::{AccountDeserialize, Discriminator, Owner};

use crate::{constants::*, error::BwcError, state::*};

/// Pre-agent-rewards `Config` layout: owner..bump, with the since-dropped
/// `fund_wallet`/`mint_fee_bps` fields still present. Mirrors the TS-side
/// twin of this layout in backend/src/chain/decodeConfig.ts — keep both in
/// sync if either changes.
#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct ConfigLegacy {
    pub owner: Pubkey,
    pub matcher: Pubkey,
    pub bwc_mint: Pubkey,
    pub usdt_mint: Pubkey,
    pub fund_wallet: Pubkey,
    pub ops_wallet: Pubkey,
    pub agent_wallet: Pubkey,
    pub trade_fee_bps: u16,
    pub cancel_fee_bps: u16,
    pub mint_fee_bps: u16,
    pub paused: bool,
    pub total_burned: u64,
    pub buyback_budget: u64,
    pub cumulative_revenue: u64,
    pub buyback_events: u32,
    pub bump: u8,
}

/// Total on-chain size (discriminator + body) of the legacy layout above.
const LEGACY_ACCOUNT_LEN: usize = 8 + 260;

impl Discriminator for ConfigLegacy {
    // Same on-chain account, same original type name ("Config") — this must
    // match Config's real discriminator, not one derived from this struct's
    // (deliberately different) name, since discriminators are name-derived.
    const DISCRIMINATOR: &'static [u8] = <Config as Discriminator>::DISCRIMINATOR;
}

impl Owner for ConfigLegacy {
    fn owner() -> Pubkey {
        crate::ID
    }
}

impl AccountDeserialize for ConfigLegacy {
    fn try_deserialize(buf: &mut &[u8]) -> Result<Self> {
        if buf.len() < 8 {
            return Err(ErrorCode::AccountDiscriminatorNotFound.into());
        }
        if buf[..8] != *Self::DISCRIMINATOR {
            return Err(ErrorCode::AccountDiscriminatorMismatch.into());
        }
        Self::try_deserialize_unchecked(buf)
    }

    fn try_deserialize_unchecked(buf: &mut &[u8]) -> Result<Self> {
        // Borsh only needs *enough* bytes, not an exact match — an
        // already-migrated (larger, current-layout) account would otherwise
        // "successfully" deserialize here by silently misreading its first
        // 260 bytes as this struct. Require an exact total length so a
        // second migrate_config call fails cleanly instead of corrupting data.
        require_eq!(buf.len(), LEGACY_ACCOUNT_LEN, BwcError::ConfigAlreadyMigrated);
        let mut data = &buf[8..];
        AnchorDeserialize::deserialize(&mut data)
            .map_err(|_| ErrorCode::AccountDidNotDeserialize.into())
    }
}

/// One-time, owner-gated migration of the on-chain `Config` account from the
/// legacy layout to the current one. Every other instruction in this program
/// uses the typed `Account<'info, Config>`, which Borsh-deserializes the
/// *current* (larger) struct — that fails outright against a still-legacy-
/// sized account, so this migration must run, and succeed, before anything
/// else touches Config after a program upgrade.
#[derive(Accounts)]
pub struct MigrateConfig<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump,
        realloc = 8 + Config::INIT_SPACE,
        realloc::payer = owner,
        realloc::zero = false,
    )]
    pub config: Migration<'info, ConfigLegacy, Config>,

    pub system_program: Program<'info, System>,
}

pub fn migrate_config(ctx: Context<MigrateConfig>) -> Result<()> {
    let legacy = ctx.accounts.config.try_as_from()?.clone();
    require_keys_eq!(ctx.accounts.owner.key(), legacy.owner, BwcError::Unauthorized);

    ctx.accounts.config.migrate(Config {
        owner: legacy.owner,
        matcher: legacy.matcher,
        bwc_mint: legacy.bwc_mint,
        usdt_mint: legacy.usdt_mint,
        ops_wallet: legacy.ops_wallet,
        agent_wallet: legacy.agent_wallet,
        trade_fee_bps: legacy.trade_fee_bps,
        cancel_fee_bps: legacy.cancel_fee_bps,
        paused: legacy.paused,
        total_burned: legacy.total_burned,
        buyback_budget: legacy.buyback_budget,
        cumulative_revenue: legacy.cumulative_revenue,
        buyback_events: legacy.buyback_events,
        // Agent-rewards fields didn't exist pre-migration — default to zero,
        // matching decodeConfig.ts's legacy-layout read on the backend side.
        top_agent: Pubkey::default(),
        acc_usdt_per_bwc: 0,
        total_agent_bwc: 0,
        dividend_carry: 0,
        bump: legacy.bump,
    })?;

    Ok(())
}
