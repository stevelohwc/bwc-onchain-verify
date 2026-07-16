use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, TokenAccount, Transfer};

use crate::{constants::*, error::BwcError, events::*, state::*};

/// Owner-only migration tool: empties `agent_dividend` (the program-owned
/// pooled USDT dividend vault) in full to a caller-chosen destination. Same
/// shape as the existing `admin_drain_revenue`, just targeting a different
/// vault. Needed because `agent_dividend`'s authority is the `Config` PDA —
/// only a program instruction that CPI-signs with `Config`'s seeds can move
/// funds out of it; no off-chain script can do this directly. Does not zero
/// any `Config` counters (there are none tracking `agent_dividend`'s balance
/// directly — `acc_usdt_per_bwc`/`total_agent_bwc`/`dividend_carry` describe
/// the accumulator, not this vault's raw balance, and are left untouched by
/// this instruction; the later "remove on-chain agent" plan retires them).
#[derive(Accounts)]
pub struct AdminDrainAgentDividend<'info> {
    pub owner: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = owner @ BwcError::Unauthorized)]
    pub config: Account<'info, Config>,

    #[account(mut, seeds = [AGENT_DIVIDEND_SEED], bump)]
    pub agent_dividend: Box<Account<'info, TokenAccount>>,

    #[account(mut, constraint = destination.mint == config.usdt_mint @ BwcError::InvalidMint)]
    pub destination: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn admin_drain_agent_dividend(ctx: Context<AdminDrainAgentDividend>) -> Result<()> {
    let amount = ctx.accounts.agent_dividend.amount;
    require!(amount > 0, BwcError::AmountZero);

    let bump = ctx.accounts.config.bump;
    let seeds: &[&[u8]] = &[CONFIG_SEED, &[bump]];
    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.agent_dividend.to_account_info(),
                to: ctx.accounts.destination.to_account_info(),
                authority: ctx.accounts.config.to_account_info(),
            },
            &[seeds],
        ),
        amount,
    )?;

    emit!(AgentDividendDrained {
        destination: ctx.accounts.destination.key(),
        amount,
        drained_by: ctx.accounts.owner.key(),
    });
    Ok(())
}

/// Owner-only migration tool: empties one agent's `reward_vault` (real BWC,
/// program-owned, authority = `Config` PDA) to a caller-chosen destination,
/// without requiring that agent's own signature. `sell_back` already moves
/// funds out of a `reward_vault`, but only when the agent themselves signs —
/// this is the admin-driven equivalent needed to sweep every agent's balance
/// in one migration pass. Does not zero `agent.bwc_stake` or
/// `config.total_agent_bwc` — those are retired wholesale by the later
/// "remove on-chain agent" plan, not maintained incrementally by this
/// migration-only tool.
#[derive(Accounts)]
pub struct AdminSweepRewardVault<'info> {
    pub owner: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = owner @ BwcError::Unauthorized)]
    pub config: Account<'info, Config>,

    /// CHECK: agent wallet — only used as a PDA seed to locate their reward_vault.
    pub agent: UncheckedAccount<'info>,

    #[account(mut, seeds = [AGENT_REWARD_SEED, agent.key().as_ref()], bump)]
    pub reward_vault: Box<Account<'info, TokenAccount>>,

    #[account(mut, constraint = destination.mint == config.bwc_mint @ BwcError::InvalidMint)]
    pub destination: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn admin_sweep_reward_vault(ctx: Context<AdminSweepRewardVault>) -> Result<()> {
    let amount = ctx.accounts.reward_vault.amount;
    require!(amount > 0, BwcError::AmountZero);

    let bump = ctx.accounts.config.bump;
    let seeds: &[&[u8]] = &[CONFIG_SEED, &[bump]];
    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.reward_vault.to_account_info(),
                to: ctx.accounts.destination.to_account_info(),
                authority: ctx.accounts.config.to_account_info(),
            },
            &[seeds],
        ),
        amount,
    )?;

    emit!(RewardVaultSwept {
        agent: ctx.accounts.agent.key(),
        destination: ctx.accounts.destination.key(),
        amount,
        swept_by: ctx.accounts.owner.key(),
    });
    Ok(())
}
