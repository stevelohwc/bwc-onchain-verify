use anchor_lang::prelude::*;

use crate::{constants::*, error::GovernanceError, events::OwnerSet, state::*};

#[derive(Accounts)]
pub struct SetOwner<'info> {
    pub owner: Signer<'info>,

    #[account(
        mut,
        seeds = [GOVERNANCE_CONFIG_SEED],
        bump = governance_config.bump,
        has_one = owner @ GovernanceError::Unauthorized
    )]
    pub governance_config: Account<'info, GovernanceConfig>,
}

pub fn handler(ctx: Context<SetOwner>, new_owner: Pubkey) -> Result<()> {
    ctx.accounts.governance_config.owner = new_owner;
    emit!(OwnerSet { new_owner });
    Ok(())
}
