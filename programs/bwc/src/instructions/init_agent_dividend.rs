use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token, TokenAccount};

use crate::{constants::*, error::BwcError, state::*};

/// One-time, owner-gated backfill of the `agent_dividend` PDA for a `Config`
/// that was `initialize`d before the agent-rewards feature added this
/// account to `Initialize`'s account list (mirrors `migrate_config`, which
/// backfills `Config`'s own layout for the same class of deployment).
#[derive(Accounts)]
pub struct InitAgentDividend<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = owner @ BwcError::Unauthorized)]
    pub config: Account<'info, Config>,

    #[account(address = config.usdt_mint)]
    pub usdt_mint: Account<'info, Mint>,

    #[account(
        init,
        payer = owner,
        seeds = [AGENT_DIVIDEND_SEED],
        bump,
        token::mint = usdt_mint,
        token::authority = config,
    )]
    pub agent_dividend: Account<'info, TokenAccount>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
}

pub fn init_agent_dividend(_ctx: Context<InitAgentDividend>) -> Result<()> {
    Ok(())
}
