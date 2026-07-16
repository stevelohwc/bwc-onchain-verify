use anchor_lang::prelude::*;

use crate::{constants::*, error::GovernanceError, events::RevenueSplitUpdated, state::*};

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct SetRevenueSplitArgs {
    pub buyback_bps: u16,
    pub agent_bps: u16,
    pub ops_bps: u16,
}

#[derive(Accounts)]
pub struct SetRevenueSplit<'info> {
    pub owner: Signer<'info>,

    #[account(
        mut,
        seeds = [GOVERNANCE_CONFIG_SEED],
        bump = governance_config.bump,
        has_one = owner @ GovernanceError::Unauthorized
    )]
    pub governance_config: Account<'info, GovernanceConfig>,
}

pub fn handler(ctx: Context<SetRevenueSplit>, args: SetRevenueSplitArgs) -> Result<()> {
    let total = (args.buyback_bps as u32) + (args.agent_bps as u32) + (args.ops_bps as u32);
    require_eq!(total, 10_000, GovernanceError::InvalidSplitBps);

    let config = &mut ctx.accounts.governance_config;
    config.buyback_bps = args.buyback_bps;
    config.agent_bps = args.agent_bps;
    config.ops_bps = args.ops_bps;

    emit!(RevenueSplitUpdated {
        buyback_bps: args.buyback_bps,
        agent_bps: args.agent_bps,
        ops_bps: args.ops_bps,
    });
    Ok(())
}
