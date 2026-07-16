use anchor_lang::prelude::*;

use crate::{constants::*, error::GovernanceError, events::CommissionScheduleUpdated, state::*};

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct SetCommissionScheduleArgs {
    pub bps: Vec<u16>,
}

#[derive(Accounts)]
#[instruction(args: SetCommissionScheduleArgs)]
pub struct SetCommissionSchedule<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,

    #[account(seeds = [GOVERNANCE_CONFIG_SEED], bump = governance_config.bump)]
    pub governance_config: Account<'info, GovernanceConfig>,

    #[account(
        mut,
        seeds = [COMMISSION_SCHEDULE_SEED],
        bump = commission_schedule.bump,
        realloc = CommissionSchedule::space_for(args.bps.len()),
        realloc::payer = authority,
        realloc::zero = false,
    )]
    pub commission_schedule: Account<'info, CommissionSchedule>,

    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<SetCommissionSchedule>, args: SetCommissionScheduleArgs) -> Result<()> {
    let config = &ctx.accounts.governance_config;
    require!(
        ctx.accounts.authority.key() == config.owner
            || ctx.accounts.authority.key() == config.matcher,
        GovernanceError::Unauthorized
    );
    require!(args.bps.len() <= MAX_COMMISSION_LEVELS, GovernanceError::ScheduleTooLong);
    let sum: u32 = args.bps.iter().map(|v| *v as u32).sum();
    require!(sum <= 10_000, GovernanceError::ScheduleBpsTooHigh);

    ctx.accounts.commission_schedule.bps = args.bps.clone();

    emit!(CommissionScheduleUpdated { bps: args.bps });
    Ok(())
}
