use anchor_lang::prelude::*;
use anchor_spl::token::{self, Mint, MintTo, Token, TokenAccount};

use crate::{constants::*, error::BwcError, state::*};

/// Owner-gated top-up of `agent_reserve` with freshly-minted BWC, signed by
/// Config's own PDA authority over `bwc_mint`. Exists because this devnet
/// mint's authority was never assigned to a real keypair — nothing else in
/// the program mints BWC, so a reserve created after the fact (via
/// `init_agent_reserve`) has no other way to receive the balance
/// `user_deposit`'s referral credit requires it to hold.
#[derive(Accounts)]
pub struct MintAgentReserve<'info> {
    pub owner: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = owner @ BwcError::Unauthorized)]
    pub config: Account<'info, Config>,

    #[account(mut, address = config.bwc_mint)]
    pub bwc_mint: Account<'info, Mint>,

    #[account(mut, seeds = [AGENT_RESERVE_SEED], bump)]
    pub agent_reserve: Account<'info, TokenAccount>,

    pub token_program: Program<'info, Token>,
}

pub fn mint_agent_reserve(ctx: Context<MintAgentReserve>, amount: u64) -> Result<()> {
    require!(amount > 0, BwcError::AmountZero);
    let seeds: &[&[u8]] = &[CONFIG_SEED, &[ctx.accounts.config.bump]];
    token::mint_to(
        CpiContext::new_with_signer(
            Token::id(),
            MintTo {
                mint: ctx.accounts.bwc_mint.to_account_info(),
                to: ctx.accounts.agent_reserve.to_account_info(),
                authority: ctx.accounts.config.to_account_info(),
            },
            &[seeds],
        ),
        amount,
    )
}
