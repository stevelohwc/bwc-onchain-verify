use anchor_lang::prelude::*;
use anchor_spl::token::{self, Burn, Mint, Token, TokenAccount, Transfer};

use crate::{constants::*, error::BwcError, events::TradeExecuted, state::*};

/// Settle a platform-matched trade between two users' locked vaults at the
/// matched price (deck slide 10: match in-platform, swap on-chain).
/// Proceeds land in the counterparty's vault and stay locked until unlocked.
#[derive(Accounts)]
pub struct ExecuteTrade<'info> {
    /// The platform matcher — the only key allowed to settle trades.
    /// Pays rent for receiving vaults that don't exist yet.
    #[account(mut)]
    pub matcher: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = matcher @ BwcError::Unauthorized
    )]
    pub config: Account<'info, Config>,

    #[account(mut, address = config.bwc_mint)]
    pub bwc_mint: Box<Account<'info, Mint>>,

    #[account(address = config.usdt_mint)]
    pub usdt_mint: Box<Account<'info, Mint>>,

    /// CHECK: seller wallet — only used as a vault PDA seed.
    pub seller: UncheckedAccount<'info>,

    /// CHECK: buyer wallet — only used as a vault PDA seed.
    pub buyer: UncheckedAccount<'info>,

    #[account(
        mut,
        seeds = [VAULT_SEED, bwc_mint.key().as_ref(), seller.key().as_ref()],
        bump
    )]
    pub seller_bwc_vault: Box<Account<'info, TokenAccount>>,

    #[account(
        mut,
        seeds = [VAULT_SEED, usdt_mint.key().as_ref(), buyer.key().as_ref()],
        bump
    )]
    pub buyer_usdt_vault: Box<Account<'info, TokenAccount>>,

    #[account(
        init_if_needed,
        payer = matcher,
        seeds = [VAULT_SEED, usdt_mint.key().as_ref(), seller.key().as_ref()],
        bump,
        token::mint = usdt_mint,
        token::authority = config
    )]
    pub seller_usdt_vault: Box<Account<'info, TokenAccount>>,

    #[account(
        init_if_needed,
        payer = matcher,
        seeds = [VAULT_SEED, bwc_mint.key().as_ref(), buyer.key().as_ref()],
        bump,
        token::mint = bwc_mint,
        token::authority = config
    )]
    pub buyer_bwc_vault: Box<Account<'info, TokenAccount>>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
}

pub fn handler(ctx: Context<ExecuteTrade>, bwc_amount: u64, price_6dp: u64) -> Result<()> {
    require!(!ctx.accounts.config.paused, BwcError::Paused);
    require!(bwc_amount > 0, BwcError::AmountZero);
    require!(price_6dp > 0, BwcError::PriceZero);
    require_keys_neq!(
        ctx.accounts.seller.key(),
        ctx.accounts.buyer.key(),
        BwcError::SelfTrade
    );
    require!(
        bwc_amount <= ctx.accounts.seller_bwc_vault.amount,
        BwcError::InsufficientLockedBalance
    );

    let cost = usdt_cost(bwc_amount, price_6dp);
    require!(cost > 0, BwcError::AmountZero);
    require!(
        cost <= ctx.accounts.buyer_usdt_vault.amount,
        BwcError::InsufficientLockedBalance
    );

    let fee = fee_amount(bwc_amount, ctx.accounts.config.trade_fee_bps);
    let bump = ctx.accounts.config.bump;
    let seeds: &[&[u8]] = &[CONFIG_SEED, &[bump]];

    // Buyer's locked USDT -> seller's locked USDT.
    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.buyer_usdt_vault.to_account_info(),
                to: ctx.accounts.seller_usdt_vault.to_account_info(),
                authority: ctx.accounts.config.to_account_info(),
            },
            &[seeds],
        ),
        cost,
    )?;

    // Trade fee is burned out of the traded BWC.
    if fee > 0 {
        token::burn(
            CpiContext::new_with_signer(
                Token::id(),
                Burn {
                    mint: ctx.accounts.bwc_mint.to_account_info(),
                    from: ctx.accounts.seller_bwc_vault.to_account_info(),
                    authority: ctx.accounts.config.to_account_info(),
                },
                &[seeds],
            ),
            fee,
        )?;
    }

    // Seller's locked BWC (net of fee) -> buyer's locked BWC.
    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.seller_bwc_vault.to_account_info(),
                to: ctx.accounts.buyer_bwc_vault.to_account_info(),
                authority: ctx.accounts.config.to_account_info(),
            },
            &[seeds],
        ),
        bwc_amount - fee,
    )?;

    let config = &mut ctx.accounts.config;
    config.total_burned = config
        .total_burned
        .checked_add(fee)
        .ok_or(BwcError::MathOverflow)?;

    emit!(TradeExecuted {
        buyer: ctx.accounts.buyer.key(),
        seller: ctx.accounts.seller.key(),
        price_6dp,
        bwc_amount,
        usdt_cost: cost,
        fee_burned: fee,
    });
    Ok(())
}
