use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, TokenAccount, Transfer};

use crate::{constants::*, error::TradingError, events::RevenueDrained, state::*};

/// Owner-only test/reset utility: empties `revenue_wallet` in full to a
/// caller-chosen destination and zeroes the accumulation counters that feed
/// it (`cumulative_revenue`, `buyback_events`), so a devnet buyback-fund
/// cycle can be re-run from $0. Does NOT touch `buyback_wallet` — that's a
/// separate account now, deliberately burn-only (no admin-drain path). See
/// docs/superpowers/specs/2026-07-13-buyback-treasury-separation-design.md.
/// `total_burned` is left untouched — it's a lifetime count of BWC actually
/// burned, not a fund balance, and resetting it wouldn't un-burn anything.
#[derive(Accounts)]
pub struct AdminDrainRevenue<'info> {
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

    #[account(mut, seeds = [REVENUE_VAULT_SEED], bump)]
    pub revenue_wallet: Box<Account<'info, TokenAccount>>,

    #[account(mut, constraint = destination.mint == trading_config.usdt_mint @ TradingError::InvalidMint)]
    pub destination: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn handler(ctx: Context<AdminDrainRevenue>) -> Result<()> {
    let amount = ctx.accounts.revenue_wallet.amount;
    require!(amount > 0, TradingError::AmountZero);

    let bump = ctx.accounts.trading_config.bump;
    let seeds: &[&[u8]] = &[TRADING_CONFIG_SEED, &[bump]];
    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.revenue_wallet.to_account_info(),
                to: ctx.accounts.destination.to_account_info(),
                authority: ctx.accounts.trading_config.to_account_info(),
            },
            &[seeds],
        ),
        amount,
    )?;

    let config = &mut ctx.accounts.trading_config;
    config.cumulative_revenue = 0;
    config.buyback_events = 0;

    emit!(RevenueDrained {
        destination: ctx.accounts.destination.key(),
        amount,
        drained_by: ctx.accounts.owner.key(),
    });
    Ok(())
}
