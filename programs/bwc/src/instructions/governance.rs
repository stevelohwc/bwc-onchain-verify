use anchor_lang::prelude::*;

use crate::{constants::*, error::BwcError, events::*, state::*};

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct SetConfigArgs {
    pub matcher: Option<Pubkey>,
    pub ops_wallet: Option<Pubkey>,
    pub agent_wallet: Option<Pubkey>,
    pub trade_fee_bps: Option<u16>,
    pub cancel_fee_bps: Option<u16>,
    pub paused: Option<bool>,
    pub top_agent: Option<Pubkey>,
}

#[derive(Accounts)]
pub struct SetConfig<'info> {
    pub owner: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = owner @ BwcError::Unauthorized
    )]
    pub config: Account<'info, Config>,
}

pub fn set_config(ctx: Context<SetConfig>, args: SetConfigArgs) -> Result<()> {
    let config = &mut ctx.accounts.config;
    if let Some(v) = args.matcher {
        config.matcher = v;
    }
    if let Some(v) = args.ops_wallet {
        config.ops_wallet = v;
    }
    if let Some(v) = args.agent_wallet {
        config.agent_wallet = v;
    }
    if let Some(v) = args.top_agent {
        config.top_agent = v;
        emit!(crate::events::TopAgentSet { top_agent: v });
    }
    require_keys_neq!(config.ops_wallet, config.agent_wallet, BwcError::DuplicateWallet);
    for v in [args.trade_fee_bps, args.cancel_fee_bps].into_iter().flatten() {
        require!(v <= 10_000, BwcError::FeeTooHigh);
    }
    if let Some(v) = args.trade_fee_bps {
        config.trade_fee_bps = v;
    }
    if let Some(v) = args.cancel_fee_bps {
        config.cancel_fee_bps = v;
    }
    if let Some(v) = args.paused {
        config.paused = v;
    }
    emit!(ConfigUpdated {
        matcher: config.matcher,
        trade_fee_bps: config.trade_fee_bps,
        cancel_fee_bps: config.cancel_fee_bps,
        paused: config.paused,
    });
    Ok(())
}
