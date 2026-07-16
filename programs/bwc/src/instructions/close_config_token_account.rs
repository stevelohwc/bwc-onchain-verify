use anchor_lang::prelude::*;
use anchor_spl::token::{self, CloseAccount, Token, TokenAccount};

use crate::{constants::*, error::BwcError, state::*};

/// Owner-gated close of any empty, Config-authority token account —
/// `agent_reserve` or an agent's `reward_vault` — freeing the PDA so it can
/// be recreated bound to a different mint (see `set_bwc_mint`). Requires a
/// zero balance so it can never be used to move funds, only to reclaim rent
/// on an account nothing has been credited to yet.
#[derive(Accounts)]
pub struct CloseConfigTokenAccount<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = owner @ BwcError::Unauthorized)]
    pub config: Account<'info, Config>,

    #[account(
        mut,
        constraint = token_account.owner == config.key() @ BwcError::Unauthorized,
        constraint = token_account.amount == 0 @ BwcError::AccountNotEmpty,
    )]
    pub token_account: Account<'info, TokenAccount>,

    /// CHECK: reclaimed rent destination — any wallet the owner chooses.
    #[account(mut)]
    pub destination: UncheckedAccount<'info>,

    pub token_program: Program<'info, Token>,
}

pub fn close_config_token_account(ctx: Context<CloseConfigTokenAccount>) -> Result<()> {
    let seeds: &[&[u8]] = &[CONFIG_SEED, &[ctx.accounts.config.bump]];
    token::close_account(CpiContext::new_with_signer(
        Token::id(),
        CloseAccount {
            account: ctx.accounts.token_account.to_account_info(),
            destination: ctx.accounts.destination.to_account_info(),
            authority: ctx.accounts.config.to_account_info(),
        },
        &[seeds],
    ))
}
