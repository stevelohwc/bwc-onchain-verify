use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token, TokenAccount};

use crate::{constants::*, error::BwcError, state::*};

/// Owner-gated (re)creation of an already-registered agent's `reward_vault`
/// — needed after `close_config_token_account` frees it so it can be
/// recreated bound to a new `bwc_mint` (see `set_bwc_mint`). `register_agent`
/// only ever creates this alongside a fresh `Agent` record, so an agent that
/// already exists has no other path back to a reward_vault under a new mint.
#[derive(Accounts)]
pub struct InitAgentRewardVault<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = owner @ BwcError::Unauthorized)]
    pub config: Account<'info, Config>,

    pub agent: Account<'info, Agent>,

    #[account(address = config.bwc_mint)]
    pub bwc_mint: Account<'info, Mint>,

    #[account(
        init,
        payer = owner,
        seeds = [AGENT_REWARD_SEED, agent.authority.as_ref()],
        bump,
        token::mint = bwc_mint,
        token::authority = config,
    )]
    pub reward_vault: Account<'info, TokenAccount>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
}

pub fn init_agent_reward_vault(_ctx: Context<InitAgentRewardVault>) -> Result<()> {
    Ok(())
}
