use anchor_lang::prelude::*;

use crate::{constants::*, error::GovernanceError, events::GovernanceConfigUpdated, state::*};

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct SetGovernanceConfigArgs {
    pub matcher: Option<Pubkey>,
    pub top_agent: Option<Pubkey>,
    pub paused: Option<bool>,
    pub trading_program: Option<Pubkey>,
}

#[derive(Accounts)]
pub struct SetGovernanceConfig<'info> {
    pub owner: Signer<'info>,

    #[account(
        mut,
        seeds = [GOVERNANCE_CONFIG_SEED],
        bump = governance_config.bump,
        has_one = owner @ GovernanceError::Unauthorized
    )]
    pub governance_config: Account<'info, GovernanceConfig>,
}

pub fn handler(ctx: Context<SetGovernanceConfig>, args: SetGovernanceConfigArgs) -> Result<()> {
    let config = &mut ctx.accounts.governance_config;
    if let Some(v) = args.matcher {
        config.matcher = v;
    }
    if let Some(v) = args.top_agent {
        config.top_agent = v;
    }
    if let Some(v) = args.paused {
        config.paused = v;
    }
    if let Some(v) = args.trading_program {
        config.trading_program = v;
    }
    emit!(GovernanceConfigUpdated {
        owner: config.owner,
        matcher: config.matcher,
        top_agent: config.top_agent,
        paused: config.paused,
        trading_program: config.trading_program,
    });
    Ok(())
}
