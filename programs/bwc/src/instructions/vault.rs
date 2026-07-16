use anchor_lang::prelude::*;
use anchor_spl::token::{self, Mint, Token, TokenAccount, Transfer};

use crate::{constants::*, error::BwcError, events::*, state::*};

/// Per-user, per-mint locked balance. The token account PDA
/// ["vault", mint, user] with authority = config IS the locked balance —
/// no extra state account needed. The platform matches trades off-chain
/// and settles between vaults via `execute_trade`.
#[derive(Accounts)]
pub struct LockTokens<'info> {
    #[account(mut)]
    pub user: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    #[account(
        constraint = mint.key() == config.bwc_mint || mint.key() == config.usdt_mint
            @ BwcError::InvalidMint
    )]
    pub mint: Box<Account<'info, Mint>>,

    #[account(
        init_if_needed,
        payer = user,
        seeds = [VAULT_SEED, mint.key().as_ref(), user.key().as_ref()],
        bump,
        token::mint = mint,
        token::authority = config
    )]
    pub vault: Box<Account<'info, TokenAccount>>,

    #[account(mut, token::mint = mint, token::authority = user)]
    pub user_token: Box<Account<'info, TokenAccount>>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
}

pub fn lock(ctx: Context<LockTokens>, amount: u64) -> Result<()> {
    require!(!ctx.accounts.config.paused, BwcError::Paused);
    require!(amount > 0, BwcError::AmountZero);

    token::transfer(
        CpiContext::new(
            Token::id(),
            Transfer {
                from: ctx.accounts.user_token.to_account_info(),
                to: ctx.accounts.vault.to_account_info(),
                authority: ctx.accounts.user.to_account_info(),
            },
        ),
        amount,
    )?;

    emit!(Locked {
        user: ctx.accounts.user.key(),
        mint: ctx.accounts.mint.key(),
        amount,
        locked_balance: ctx.accounts.vault.amount + amount,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct UnlockTokens<'info> {
    #[account(mut)]
    pub user: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    #[account(
        mut,
        seeds = [VAULT_SEED, vault.mint.as_ref(), user.key().as_ref()],
        bump
    )]
    pub vault: Box<Account<'info, TokenAccount>>,

    #[account(mut, token::mint = vault.mint, token::authority = user)]
    pub user_token: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

/// Withdraw locked tokens. Deliberately works while paused — users can
/// always exit.
pub fn unlock(ctx: Context<UnlockTokens>, amount: u64) -> Result<()> {
    require!(amount > 0, BwcError::AmountZero);
    require!(
        amount <= ctx.accounts.vault.amount,
        BwcError::InsufficientLockedBalance
    );

    let seeds: &[&[u8]] = &[CONFIG_SEED, &[ctx.accounts.config.bump]];
    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.vault.to_account_info(),
                to: ctx.accounts.user_token.to_account_info(),
                authority: ctx.accounts.config.to_account_info(),
            },
            &[seeds],
        ),
        amount,
    )?;

    emit!(Unlocked {
        user: ctx.accounts.user.key(),
        mint: ctx.accounts.vault.mint,
        amount,
        locked_balance: ctx.accounts.vault.amount - amount,
    });
    Ok(())
}
