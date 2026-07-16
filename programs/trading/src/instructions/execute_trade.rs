use anchor_lang::prelude::*;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token::{self, Burn, Mint, Token, TokenAccount, Transfer};

use crate::{constants::*, error::TradingError, events::TradeExecuted, state::*};

#[derive(Accounts)]
pub struct ExecuteTrade<'info> {
    /// The platform matcher — the only key allowed to settle trades.
    #[account(mut)]
    pub matcher: Signer<'info>,

    #[account(
        seeds = [governance::GOVERNANCE_CONFIG_SEED],
        bump = governance_config.bump,
        seeds::program = governance::ID
    )]
    pub governance_config: Box<Account<'info, governance::state::GovernanceConfig>>,

    #[account(mut, seeds = [TRADING_CONFIG_SEED], bump = trading_config.bump)]
    pub trading_config: Box<Account<'info, TradingConfig>>,

    #[account(mut, address = trading_config.bwc_mint)]
    pub bwc_mint: Box<Account<'info, Mint>>,

    #[account(address = trading_config.usdt_mint)]
    pub usdt_mint: Box<Account<'info, Mint>>,

    /// CHECK: seller wallet — only used as a vault PDA seed and as the
    /// destination ATA's owner. Never a signer.
    pub seller: UncheckedAccount<'info>,

    /// CHECK: buyer wallet — only used as a vault PDA seed and as the
    /// destination ATA's owner. Never a signer.
    pub buyer: UncheckedAccount<'info>,

    /// The seller's locked BWC collateral — what they're offering to sell.
    /// Stays a vault: the matcher settles asynchronously, so this has to
    /// already be under program custody to guarantee delivery.
    #[account(mut, seeds = [VAULT_SEED, bwc_mint.key().as_ref(), seller.key().as_ref()], bump)]
    pub seller_bwc_vault: Box<Account<'info, TokenAccount>>,

    /// The buyer's locked USDT collateral — what they're offering to pay.
    /// Same reasoning as `seller_bwc_vault`.
    #[account(mut, seeds = [VAULT_SEED, usdt_mint.key().as_ref(), buyer.key().as_ref()], bump)]
    pub buyer_usdt_vault: Box<Account<'info, TokenAccount>>,

    /// CHECK: mint validated via the `associated_token::mint` constraint below.
    /// The seller's own wallet ATA, not a locked vault — a filled trade is a
    /// completed settlement, so proceeds should be immediately spendable
    /// rather than requiring a follow-up `unlock` tx (same reasoning as
    /// buyback_burn's `seller_usdt_ata` / redeem_commission's `agent_usdt_ata`).
    #[account(
        init_if_needed,
        payer = matcher,
        associated_token::mint = usdt_mint,
        associated_token::authority = seller
    )]
    pub seller_usdt_ata: Box<Account<'info, TokenAccount>>,

    /// CHECK: mint validated via the `associated_token::mint` constraint below.
    /// The buyer's own wallet ATA — same reasoning as `seller_usdt_ata`.
    #[account(
        init_if_needed,
        payer = matcher,
        associated_token::mint = bwc_mint,
        associated_token::authority = buyer
    )]
    pub buyer_bwc_ata: Box<Account<'info, TokenAccount>>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
}

pub fn handler<'info>(ctx: Context<'info, ExecuteTrade<'info>>, bwc_amount: u64, price_6dp: u64) -> Result<()> {
    require!(!ctx.accounts.governance_config.paused, TradingError::Paused);
    require_keys_eq!(ctx.accounts.matcher.key(), ctx.accounts.governance_config.matcher, TradingError::Unauthorized);
    require!(bwc_amount > 0, TradingError::AmountZero);
    require!(price_6dp > 0, TradingError::PriceZero);
    require_keys_neq!(ctx.accounts.seller.key(), ctx.accounts.buyer.key(), TradingError::SelfTrade);
    require!(
        bwc_amount <= ctx.accounts.seller_bwc_vault.amount,
        TradingError::InsufficientLockedBalance
    );

    let cost = usdt_cost(bwc_amount, price_6dp);
    require!(cost > 0, TradingError::AmountZero);
    require!(
        cost <= ctx.accounts.buyer_usdt_vault.amount,
        TradingError::InsufficientLockedBalance
    );

    let fee = fee_amount(bwc_amount, ctx.accounts.trading_config.trade_fee_bps);
    let bump = ctx.accounts.trading_config.bump;
    let seeds: &[&[u8]] = &[TRADING_CONFIG_SEED, &[bump]];

    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.buyer_usdt_vault.to_account_info(),
                to: ctx.accounts.seller_usdt_ata.to_account_info(),
                authority: ctx.accounts.trading_config.to_account_info(),
            },
            &[seeds],
        ),
        cost,
    )?;

    if fee > 0 {
        token::burn(
            CpiContext::new_with_signer(
                Token::id(),
                Burn {
                    mint: ctx.accounts.bwc_mint.to_account_info(),
                    from: ctx.accounts.seller_bwc_vault.to_account_info(),
                    authority: ctx.accounts.trading_config.to_account_info(),
                },
                &[seeds],
            ),
            fee,
        )?;
    }

    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.seller_bwc_vault.to_account_info(),
                to: ctx.accounts.buyer_bwc_ata.to_account_info(),
                authority: ctx.accounts.trading_config.to_account_info(),
            },
            &[seeds],
        ),
        bwc_amount - fee,
    )?;

    ctx.accounts.trading_config.total_burned = ctx
        .accounts
        .trading_config
        .total_burned
        .checked_add(fee)
        .ok_or(TradingError::MathOverflow)?;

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
