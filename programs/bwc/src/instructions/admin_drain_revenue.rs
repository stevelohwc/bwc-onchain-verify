use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, TokenAccount, Transfer};

use crate::{constants::*, error::BwcError, events::RevenueDrained, state::*};

/// Owner-only test/reset utility: empties `revenue_vault` in full to a
/// caller-chosen destination and zeroes the buyback-side counters that feed
/// it (`buyback_budget`, `cumulative_revenue`, `buyback_events`), so a
/// devnet buyback-fund cycle can be re-run from $0. Does not touch the
/// separate `agent_dividend` vault or its counters (`dividend_carry`,
/// `acc_usdt_per_bwc`, `total_agent_bwc`) — those describe a different
/// vault this instruction never moves funds out of. `total_burned` is also
/// left untouched — it's a lifetime count of BWC actually burned, not a
/// fund balance, and resetting it wouldn't un-burn anything.
#[derive(Accounts)]
pub struct AdminDrainRevenue<'info> {
    pub owner: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = owner @ BwcError::Unauthorized
    )]
    pub config: Account<'info, Config>,

    #[account(mut, seeds = [REVENUE_VAULT_SEED], bump)]
    pub revenue_vault: Box<Account<'info, TokenAccount>>,

    #[account(mut, constraint = destination.mint == config.usdt_mint @ BwcError::InvalidMint)]
    pub destination: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn admin_drain_revenue(ctx: Context<AdminDrainRevenue>) -> Result<()> {
    let amount = ctx.accounts.revenue_vault.amount;
    require!(amount > 0, BwcError::AmountZero);

    let bump = ctx.accounts.config.bump;
    let seeds: &[&[u8]] = &[CONFIG_SEED, &[bump]];
    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.revenue_vault.to_account_info(),
                to: ctx.accounts.destination.to_account_info(),
                authority: ctx.accounts.config.to_account_info(),
            },
            &[seeds],
        ),
        amount,
    )?;

    let config = &mut ctx.accounts.config;
    config.buyback_budget = 0;
    config.cumulative_revenue = 0;
    config.buyback_events = 0;

    emit!(RevenueDrained {
        destination: ctx.accounts.destination.key(),
        amount,
        drained_by: ctx.accounts.owner.key(),
    });
    Ok(())
}
