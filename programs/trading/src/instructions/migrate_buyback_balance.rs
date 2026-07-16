use anchor_lang::prelude::*;
use anchor_spl::token::{self, Mint, Token, TokenAccount, Transfer};

use crate::{constants::*, error::TradingError, events::BuybackBalanceMigrated, state::*};

/// One-time owner-only migration: physically moves the legacy in-place
/// buyback earmark (accumulated as `trading_config.buyback_budget` inside
/// `revenue_wallet`, back when the buyback tranche wasn't a separate
/// account) into the new `buyback_wallet` PDA, then zeroes the counter.
/// `init_if_needed`s `buyback_wallet` since the already-deployed staging
/// program's own `initialize` ran before this account existed — a fresh
/// deploy's `initialize` creates it upfront instead, so this is a no-op
/// account-creation there. Errors on a second call (buyback_budget already
/// 0) instead of silently no-op'ing. See
/// docs/superpowers/specs/2026-07-13-buyback-treasury-separation-design.md.
#[derive(Accounts)]
pub struct MigrateBuybackBalance<'info> {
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

    #[account(mut, seeds = [REVENUE_VAULT_SEED], bump)]
    pub revenue_wallet: Box<Account<'info, TokenAccount>>,

    #[account(address = trading_config.usdt_mint)]
    pub usdt_mint: Box<Account<'info, Mint>>,

    #[account(
        init_if_needed,
        payer = owner,
        seeds = [BUYBACK_VAULT_SEED],
        bump,
        token::mint = usdt_mint,
        token::authority = trading_config
    )]
    pub buyback_wallet: Box<Account<'info, TokenAccount>>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
}

pub fn handler(ctx: Context<MigrateBuybackBalance>) -> Result<()> {
    let amount = ctx.accounts.trading_config.buyback_budget;
    require!(amount > 0, TradingError::AmountZero);

    let bump = ctx.accounts.trading_config.bump;
    let seeds: &[&[u8]] = &[TRADING_CONFIG_SEED, &[bump]];
    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.revenue_wallet.to_account_info(),
                to: ctx.accounts.buyback_wallet.to_account_info(),
                authority: ctx.accounts.trading_config.to_account_info(),
            },
            &[seeds],
        ),
        amount,
    )?;

    ctx.accounts.trading_config.buyback_budget = 0;

    emit!(BuybackBalanceMigrated {
        buyback_wallet: ctx.accounts.buyback_wallet.key(),
        amount,
        migrated_by: ctx.accounts.owner.key(),
    });
    Ok(())
}
