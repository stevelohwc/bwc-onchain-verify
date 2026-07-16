use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token, TokenAccount};

use crate::{constants::*, error::TradingError, events::TradingInitialized, state::*};

#[derive(AnchorSerialize, AnchorDeserialize)]
pub struct InitTradingArgs {
    pub fund_wallet: Pubkey,
    pub ops_wallet: Pubkey,
    pub commission_wallet: Pubkey,
    pub agent_bwc_treasury: Pubkey,
}

#[derive(Accounts)]
pub struct InitializeTrading<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,

    #[account(
        init,
        payer = payer,
        space = 8 + TradingConfig::INIT_SPACE,
        seeds = [TRADING_CONFIG_SEED],
        bump
    )]
    pub trading_config: Account<'info, TradingConfig>,

    /// The existing, externally-created BWC mint (same one `governance`/`agent` reference).
    pub bwc_mint: Account<'info, Mint>,

    /// The quote mint (USDT, 6 decimals).
    pub usdt_mint: Account<'info, Mint>,

    #[account(
        init,
        payer = payer,
        seeds = [REVENUE_VAULT_SEED],
        bump,
        token::mint = usdt_mint,
        token::authority = trading_config
    )]
    pub revenue_wallet: Account<'info, TokenAccount>,

    #[account(
        init,
        payer = payer,
        seeds = [BUYBACK_VAULT_SEED],
        bump,
        token::mint = usdt_mint,
        token::authority = trading_config
    )]
    pub buyback_wallet: Account<'info, TokenAccount>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
}

pub fn handler(ctx: Context<InitializeTrading>, args: InitTradingArgs) -> Result<()> {
    require!(ctx.accounts.bwc_mint.decimals == 8, TradingError::WrongDecimals);
    require!(ctx.accounts.usdt_mint.decimals == 6, TradingError::WrongDecimals);

    let trading_config = &mut ctx.accounts.trading_config;
    trading_config.bwc_mint = ctx.accounts.bwc_mint.key();
    trading_config.usdt_mint = ctx.accounts.usdt_mint.key();
    trading_config.fund_wallet = args.fund_wallet;
    trading_config.ops_wallet = args.ops_wallet;
    trading_config.commission_wallet = args.commission_wallet;
    trading_config.agent_bwc_treasury = args.agent_bwc_treasury;
    trading_config.trade_fee_bps = DEFAULT_TRADE_FEE_BPS;
    trading_config.cancel_fee_bps = DEFAULT_CANCEL_FEE_BPS;
    trading_config.total_burned = 0;
    trading_config.buyback_budget = 0;
    trading_config.cumulative_revenue = 0;
    trading_config.buyback_events = 0;
    trading_config.bwc_sale_price_6dp = 0; // set for real by init_bwc_sale_pool
    trading_config.bump = ctx.bumps.trading_config;

    emit!(TradingInitialized {
        bwc_mint: ctx.accounts.bwc_mint.key(),
        usdt_mint: ctx.accounts.usdt_mint.key(),
        fund_wallet: args.fund_wallet,
        ops_wallet: args.ops_wallet,
        commission_wallet: args.commission_wallet,
        agent_bwc_treasury: args.agent_bwc_treasury,
    });
    Ok(())
}
