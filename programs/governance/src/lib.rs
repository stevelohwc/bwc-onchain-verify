pub mod constants;
pub mod error;
pub mod events;
pub mod instructions;
pub mod state;

use anchor_lang::prelude::*;

pub use constants::*;
pub use instructions::*;
pub use state::*;

declare_id!("EoFAmkxKYqXcMJiHu3q8Tu7gUbE42LgjRFVmK2WPJuJs");

#[program]
pub mod governance {
    use super::*;

    pub fn initialize_governance(
        ctx: Context<InitializeGovernance>,
        args: InitGovernanceArgs,
    ) -> Result<()> {
        instructions::initialize::handler(ctx, args)
    }

    pub fn set_owner(ctx: Context<SetOwner>, new_owner: Pubkey) -> Result<()> {
        instructions::set_owner::handler(ctx, new_owner)
    }

    pub fn set_governance_config(
        ctx: Context<SetGovernanceConfig>,
        args: SetGovernanceConfigArgs,
    ) -> Result<()> {
        instructions::set_governance_config::handler(ctx, args)
    }

    pub fn set_revenue_split(
        ctx: Context<SetRevenueSplit>,
        args: SetRevenueSplitArgs,
    ) -> Result<()> {
        instructions::set_revenue_split::handler(ctx, args)
    }

    pub fn set_commission_schedule(
        ctx: Context<SetCommissionSchedule>,
        args: SetCommissionScheduleArgs,
    ) -> Result<()> {
        instructions::set_commission_schedule::handler(ctx, args)
    }
}
