use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token, TokenAccount};

use crate::{constants::*, error::BwcError, events::Initialized, state::*};

#[derive(AnchorSerialize, AnchorDeserialize)]
pub struct InitArgs {
    pub matcher: Pubkey,
    pub ops_wallet: Pubkey,
    pub agent_wallet: Pubkey,
}

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,

    #[account(
        init,
        payer = payer,
        space = 8 + Config::INIT_SPACE,
        seeds = [CONFIG_SEED],
        bump
    )]
    pub config: Account<'info, Config>,

    /// The existing, externally-created BWC mint (8 decimals, fixed supply).
    pub bwc_mint: Account<'info, Mint>,

    /// The quote mint (USDT, 6 decimals).
    pub usdt_mint: Account<'info, Mint>,

    #[account(
        init,
        payer = payer,
        seeds = [REVENUE_VAULT_SEED],
        bump,
        token::mint = usdt_mint,
        token::authority = config
    )]
    pub revenue_vault: Account<'info, TokenAccount>,

    #[account(
        init,
        payer = payer,
        seeds = [AGENT_RESERVE_SEED],
        bump,
        token::mint = bwc_mint,
        token::authority = config
    )]
    pub agent_reserve: Account<'info, TokenAccount>,

    #[account(
        init,
        payer = payer,
        seeds = [AGENT_DIVIDEND_SEED],
        bump,
        token::mint = usdt_mint,
        token::authority = config
    )]
    pub agent_dividend: Account<'info, TokenAccount>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
}

pub fn handler(ctx: Context<Initialize>, args: InitArgs) -> Result<()> {
    require!(ctx.accounts.bwc_mint.decimals == 8, BwcError::WrongDecimals);
    require!(ctx.accounts.usdt_mint.decimals == 6, BwcError::WrongDecimals);
    require_keys_neq!(args.ops_wallet, args.agent_wallet, BwcError::DuplicateWallet);

    let config = &mut ctx.accounts.config;
    config.owner = ctx.accounts.payer.key();
    config.matcher = args.matcher;
    config.bwc_mint = ctx.accounts.bwc_mint.key();
    config.usdt_mint = ctx.accounts.usdt_mint.key();
    config.ops_wallet = args.ops_wallet;
    config.agent_wallet = args.agent_wallet;
    config.trade_fee_bps = DEFAULT_TRADE_FEE_BPS;
    config.cancel_fee_bps = DEFAULT_CANCEL_FEE_BPS;
    config.paused = false;
    config.total_burned = 0;
    config.buyback_budget = 0;
    config.cumulative_revenue = 0;
    config.buyback_events = 0;
    config.top_agent = ctx.accounts.payer.key();
    config.acc_usdt_per_bwc = 0;
    config.total_agent_bwc = 0;
    config.dividend_carry = 0;
    config.bump = ctx.bumps.config;

    emit!(Initialized {
        bwc_mint: ctx.accounts.bwc_mint.key(),
        usdt_mint: ctx.accounts.usdt_mint.key(),
        supply: ctx.accounts.bwc_mint.supply,
    });
    Ok(())
}
