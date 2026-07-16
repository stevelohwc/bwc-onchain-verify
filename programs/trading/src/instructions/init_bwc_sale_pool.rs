use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token, TokenAccount};

use crate::{constants::*, error::TradingError, events::BwcSalePoolInitialized, state::*};

#[derive(Accounts)]
pub struct InitBwcSalePool<'info> {
    #[account(mut)]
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

    #[account(address = trading_config.bwc_mint)]
    pub bwc_mint: Box<Account<'info, Mint>>,

    #[account(
        init,
        payer = owner,
        seeds = [BWC_SALE_POOL_SEED],
        bump,
        token::mint = bwc_mint,
        token::authority = trading_config
    )]
    pub bwc_sale_pool: Box<Account<'info, TokenAccount>>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
}

pub fn handler(ctx: Context<InitBwcSalePool>) -> Result<()> {
    ctx.accounts.trading_config.bwc_sale_price_6dp = DEFAULT_BWC_SALE_PRICE_6DP;

    emit!(BwcSalePoolInitialized {
        bwc_sale_pool: ctx.accounts.bwc_sale_pool.key(),
        bwc_sale_price_6dp: DEFAULT_BWC_SALE_PRICE_6DP,
    });
    Ok(())
}
