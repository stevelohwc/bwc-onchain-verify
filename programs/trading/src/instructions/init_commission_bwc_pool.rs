use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token, TokenAccount};

use crate::{constants::*, error::TradingError, events::CommissionBwcPoolInitialized, state::*};

/// Owner-only, one-time: creates the "Commission Treasury" BWC pool
/// (program-owned PDA) that backs the per-purchase referral-commission
/// transfer in buy_bwc/user_deposit. Mirrors init_bwc_sale_pool exactly.
/// Needs a manual BWC top-up after this runs — BWC's mint authority is
/// revoked, so this can only ever be pre-funded from existing holdings,
/// never minted on demand. See
/// docs/superpowers/specs/2026-07-04-trading-commission-backing-design.md §2.
#[derive(Accounts)]
pub struct InitCommissionBwcPool<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(
        seeds = [governance::GOVERNANCE_CONFIG_SEED],
        bump = governance_config.bump,
        seeds::program = governance::ID,
        has_one = owner @ TradingError::Unauthorized
    )]
    pub governance_config: Box<Account<'info, governance::state::GovernanceConfig>>,

    #[account(seeds = [TRADING_CONFIG_SEED], bump = trading_config.bump)]
    pub trading_config: Box<Account<'info, TradingConfig>>,

    #[account(address = trading_config.bwc_mint)]
    pub bwc_mint: Box<Account<'info, Mint>>,

    #[account(
        init,
        payer = owner,
        seeds = [COMMISSION_BWC_POOL_SEED],
        bump,
        token::mint = bwc_mint,
        token::authority = trading_config
    )]
    pub commission_bwc_pool: Box<Account<'info, TokenAccount>>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
}

pub fn handler(ctx: Context<InitCommissionBwcPool>) -> Result<()> {
    emit!(CommissionBwcPoolInitialized {
        commission_bwc_pool: ctx.accounts.commission_bwc_pool.key(),
    });
    Ok(())
}
