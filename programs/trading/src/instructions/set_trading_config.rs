use anchor_lang::prelude::*;

use crate::{constants::*, error::TradingError, events::TradingConfigUpdated, state::*};

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct SetTradingConfigArgs {
    pub trade_fee_bps: Option<u16>,
    pub cancel_fee_bps: Option<u16>,
    pub fund_wallet: Option<Pubkey>,
    pub ops_wallet: Option<Pubkey>,
    pub commission_wallet: Option<Pubkey>,
    pub agent_bwc_treasury: Option<Pubkey>,
}

#[derive(Accounts)]
pub struct SetTradingConfig<'info> {
    pub owner: Signer<'info>,

    #[account(
        seeds = [governance::GOVERNANCE_CONFIG_SEED],
        bump = governance_config.bump,
        seeds::program = governance::ID,
        has_one = owner @ TradingError::Unauthorized
    )]
    pub governance_config: Box<Account<'info, governance::state::GovernanceConfig>>,

    #[account(mut, seeds = [TRADING_CONFIG_SEED], bump = trading_config.bump)]
    pub trading_config: Box<Account<'info, TradingConfig>>,
}

pub fn handler(ctx: Context<SetTradingConfig>, args: SetTradingConfigArgs) -> Result<()> {
    for v in [args.trade_fee_bps, args.cancel_fee_bps].into_iter().flatten() {
        require!(v <= 10_000, TradingError::FeeTooHigh);
    }

    let config = &mut ctx.accounts.trading_config;
    if let Some(v) = args.trade_fee_bps {
        config.trade_fee_bps = v;
    }
    if let Some(v) = args.cancel_fee_bps {
        config.cancel_fee_bps = v;
    }
    if let Some(v) = args.fund_wallet {
        config.fund_wallet = v;
    }
    if let Some(v) = args.ops_wallet {
        config.ops_wallet = v;
    }
    if let Some(v) = args.commission_wallet {
        config.commission_wallet = v;
    }
    if let Some(v) = args.agent_bwc_treasury {
        config.agent_bwc_treasury = v;
    }

    emit!(TradingConfigUpdated {
        trade_fee_bps: config.trade_fee_bps,
        cancel_fee_bps: config.cancel_fee_bps,
        fund_wallet: config.fund_wallet,
        ops_wallet: config.ops_wallet,
        commission_wallet: config.commission_wallet,
        agent_bwc_treasury: config.agent_bwc_treasury,
    });
    Ok(())
}
