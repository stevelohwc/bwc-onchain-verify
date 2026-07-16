use anchor_lang::prelude::*;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token::{self, Burn, Mint, Token, TokenAccount, Transfer};

use crate::{constants::*, error::TradingError, events::BuybackBurned, state::*};

#[derive(Accounts)]
pub struct BuybackBurn<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,

    #[account(
        seeds = [governance::GOVERNANCE_CONFIG_SEED],
        bump = governance_config.bump,
        seeds::program = governance::ID
    )]
    pub governance_config: Box<Account<'info, governance::state::GovernanceConfig>>,

    #[account(mut, seeds = [TRADING_CONFIG_SEED], bump = trading_config.bump)]
    pub trading_config: Box<Account<'info, TradingConfig>>,

    #[account(mut, seeds = [BUYBACK_VAULT_SEED], bump)]
    pub buyback_wallet: Box<Account<'info, TokenAccount>>,

    #[account(mut, address = trading_config.bwc_mint)]
    pub bwc_mint: Box<Account<'info, Mint>>,

    #[account(address = trading_config.usdt_mint)]
    pub usdt_mint: Box<Account<'info, Mint>>,

    /// CHECK: seller wallet — only used as a vault PDA seed and as the
    /// destination ATA's owner. Never a signer.
    pub seller: UncheckedAccount<'info>,

    #[account(mut, seeds = [VAULT_SEED, bwc_mint.key().as_ref(), seller.key().as_ref()], bump)]
    pub seller_bwc_vault: Box<Account<'info, TokenAccount>>,

    /// CHECK: mint validated via the `associated_token::mint` constraint below.
    /// The seller's own wallet ATA, not a locked vault — a buyback match is a
    /// guaranteed $1-equivalent exit (same reasoning as redeem_commission's
    /// agent_usdt_ata), so proceeds should be immediately spendable, not
    /// require a follow-up `unlock` transaction from the seller.
    #[account(
        init_if_needed,
        payer = authority,
        associated_token::mint = usdt_mint,
        associated_token::authority = seller
    )]
    pub seller_usdt_ata: Box<Account<'info, TokenAccount>>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
}

/// Buy `bwc_amount` out of a seller's locked vault using the buyback
/// wallet's own real balance, and burn it on the spot — supply decreases,
/// burn price rises. Proceeds land directly in the seller's own wallet (not
/// a locked vault) — a buyback match is a guaranteed exit, so it shouldn't
/// require an extra `unlock` step to become spendable.
pub fn handler<'info>(ctx: Context<'info, BuybackBurn<'info>>, bwc_amount: u64, price_6dp: u64) -> Result<()> {
    require_keys_eq!(
        ctx.accounts.authority.key(),
        ctx.accounts.governance_config.matcher,
        TradingError::Unauthorized
    );
    require!(bwc_amount > 0, TradingError::AmountZero);
    require!(price_6dp > 0, TradingError::PriceZero);
    // No price ceiling: the buyback consumes every listing cheapest-first
    // purely until buyback_wallet runs out (checked below) — it's no longer
    // bounded to the live NTA.
    require!(
        bwc_amount <= ctx.accounts.seller_bwc_vault.amount,
        TradingError::InsufficientLockedBalance
    );

    let cost = usdt_cost(bwc_amount, price_6dp);
    require!(cost > 0, TradingError::AmountZero);
    require!(
        cost <= ctx.accounts.buyback_wallet.amount,
        TradingError::InsufficientBuybackBudget
    );

    let bump = ctx.accounts.trading_config.bump;
    let seeds: &[&[u8]] = &[TRADING_CONFIG_SEED, &[bump]];
    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.buyback_wallet.to_account_info(),
                to: ctx.accounts.seller_usdt_ata.to_account_info(),
                authority: ctx.accounts.trading_config.to_account_info(),
            },
            &[seeds],
        ),
        cost,
    )?;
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
        bwc_amount,
    )?;

    ctx.accounts.trading_config.total_burned = ctx
        .accounts
        .trading_config
        .total_burned
        .checked_add(bwc_amount)
        .ok_or(TradingError::MathOverflow)?;

    ctx.accounts.bwc_mint.reload()?;
    let new_supply = ctx.accounts.bwc_mint.supply;

    emit!(BuybackBurned {
        seller: ctx.accounts.seller.key(),
        usdt_cost: cost,
        bwc_burned: bwc_amount,
        new_supply,
        new_price_6dp: burn_price_6dp(new_supply),
    });

    Ok(())
}
