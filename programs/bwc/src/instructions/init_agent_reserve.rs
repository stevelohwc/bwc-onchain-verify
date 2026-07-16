use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token, TokenAccount};

use crate::{constants::*, error::BwcError, state::*};

/// One-time, owner-gated backfill of the `agent_reserve` PDA for a `Config`
/// that was `initialize`d before the agent-rewards feature added this
/// account to `Initialize`'s account list (mirrors `init_agent_dividend`,
/// which backfills the sibling `agent_dividend` PDA for the same class of
/// deployment).
#[derive(Accounts)]
pub struct InitAgentReserve<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = owner @ BwcError::Unauthorized)]
    pub config: Account<'info, Config>,

    #[account(address = config.bwc_mint)]
    pub bwc_mint: Account<'info, Mint>,

    #[account(
        init,
        payer = owner,
        seeds = [AGENT_RESERVE_SEED],
        bump,
        token::mint = bwc_mint,
        token::authority = config,
    )]
    pub agent_reserve: Account<'info, TokenAccount>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
}

pub fn init_agent_reserve(_ctx: Context<InitAgentReserve>) -> Result<()> {
    Ok(())
}
