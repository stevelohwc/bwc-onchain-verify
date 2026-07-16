use anchor_lang::prelude::*;

use crate::{constants::*, events::GovernanceInitialized, state::*};

#[derive(AnchorSerialize, AnchorDeserialize)]
pub struct InitGovernanceArgs {
    pub matcher: Pubkey,
    /// Defaults to `payer` (the initializing owner) when `None`.
    pub top_agent: Option<Pubkey>,
}

#[derive(Accounts)]
pub struct InitializeGovernance<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,

    #[account(
        init,
        payer = payer,
        space = 8 + GovernanceConfig::INIT_SPACE,
        seeds = [GOVERNANCE_CONFIG_SEED],
        bump
    )]
    pub governance_config: Account<'info, GovernanceConfig>,

    #[account(
        init,
        payer = payer,
        space = CommissionSchedule::space_for(INITIAL_COMMISSION_BPS.len()),
        seeds = [COMMISSION_SCHEDULE_SEED],
        bump
    )]
    pub commission_schedule: Account<'info, CommissionSchedule>,

    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<InitializeGovernance>, args: InitGovernanceArgs) -> Result<()> {
    let owner = ctx.accounts.payer.key();
    let top_agent = args.top_agent.unwrap_or(owner);

    let governance_config = &mut ctx.accounts.governance_config;
    governance_config.owner = owner;
    governance_config.matcher = args.matcher;
    governance_config.top_agent = top_agent;
    governance_config.paused = false;
    governance_config.buyback_bps = INITIAL_BUYBACK_BPS;
    governance_config.agent_bps = INITIAL_AGENT_BPS;
    governance_config.ops_bps = INITIAL_OPS_BPS;
    governance_config.trading_program = Pubkey::default();
    governance_config.bump = ctx.bumps.governance_config;

    let commission_schedule = &mut ctx.accounts.commission_schedule;
    commission_schedule.bps = INITIAL_COMMISSION_BPS.to_vec();
    commission_schedule.bump = ctx.bumps.commission_schedule;

    emit!(GovernanceInitialized {
        owner,
        matcher: args.matcher,
        top_agent,
        paused: governance_config.paused,
        buyback_bps: governance_config.buyback_bps,
        agent_bps: governance_config.agent_bps,
        ops_bps: governance_config.ops_bps,
        commission_bps: commission_schedule.bps.clone(),
        trading_program: Pubkey::default(),
    });
    Ok(())
}
