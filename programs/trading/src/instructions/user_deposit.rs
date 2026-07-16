use anchor_lang::prelude::*;
use anchor_spl::token::{self, Mint, Token, TokenAccount, Transfer};

use crate::{constants::*, error::TradingError, events::*, state::*};

#[derive(Accounts)]
pub struct UserDeposit<'info> {
    #[account(mut)]
    pub user: Signer<'info>,

    #[account(
        seeds = [governance::GOVERNANCE_CONFIG_SEED],
        bump = governance_config.bump,
        seeds::program = governance::ID
    )]
    pub governance_config: Box<Account<'info, governance::state::GovernanceConfig>>,

    #[account(
        seeds = [governance::COMMISSION_SCHEDULE_SEED],
        bump = commission_schedule.bump,
        seeds::program = governance::ID
    )]
    pub commission_schedule: Box<Account<'info, governance::state::CommissionSchedule>>,

    #[account(mut, seeds = [TRADING_CONFIG_SEED], bump = trading_config.bump)]
    pub trading_config: Box<Account<'info, TradingConfig>>,

    /// Fund Treasury's own USDT ATA. Must already exist — validated against
    /// trading_config.fund_wallet in the handler body.
    #[account(mut, token::mint = trading_config.usdt_mint)]
    pub fund_wallet_ata: Box<Account<'info, TokenAccount>>,

    #[account(mut, token::mint = trading_config.usdt_mint, token::authority = user)]
    pub user_usdt: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [COMMISSION_BWC_POOL_SEED], bump)]
    pub commission_bwc_pool: Box<Account<'info, TokenAccount>>,

    /// The Agent BWC Treasury's own BWC ATA. Must already exist — validated
    /// against trading_config.agent_bwc_treasury in the handler body.
    #[account(mut, token::mint = trading_config.bwc_mint)]
    pub agent_bwc_treasury_ata: Box<Account<'info, TokenAccount>>,

    /// Read for live supply — commission backing prices off the same NTA
    /// formula buy_bwc uses, not a fixed peg.
    #[account(address = trading_config.bwc_mint)]
    pub bwc_mint: Box<Account<'info, Mint>>,

    pub token_program: Program<'info, Token>,
}

pub fn handler<'info>(ctx: Context<'info, UserDeposit<'info>>, amount: u64) -> Result<()> {
    require!(!ctx.accounts.governance_config.paused, TradingError::Paused);
    require!(amount > 0, TradingError::AmountZero);

    require_keys_eq!(
        ctx.accounts.fund_wallet_ata.key(),
        anchor_spl::associated_token::get_associated_token_address(
            &ctx.accounts.trading_config.fund_wallet,
            &ctx.accounts.trading_config.usdt_mint
        ),
        TradingError::InvalidAta
    );
    require_keys_eq!(
        ctx.accounts.agent_bwc_treasury_ata.key(),
        anchor_spl::associated_token::get_associated_token_address(
            &ctx.accounts.trading_config.agent_bwc_treasury,
            &ctx.accounts.trading_config.bwc_mint
        ),
        TradingError::InvalidAta
    );

    let price = burn_price_6dp(ctx.accounts.bwc_mint.supply);
    require!(price > 0, TradingError::PriceZero);

    let total_referral_bps: u64 = ctx.accounts.commission_schedule.bps.iter().map(|&b| b as u64).sum();
    require!(total_referral_bps <= 10_000, TradingError::InvalidCommissionSchedule);
    let commission_usdt_equiv = ((amount as u128) * (total_referral_bps as u128) / 10_000) as u64;
    let commission_bwc = bwc_for_usdt(commission_usdt_equiv, price);
    require!(
        commission_bwc <= ctx.accounts.commission_bwc_pool.amount,
        TradingError::InsufficientCommissionPoolBalance
    );

    let bump = ctx.accounts.trading_config.bump;
    let seeds: &[&[u8]] = &[TRADING_CONFIG_SEED, &[bump]];

    // 1. user -> fund_wallet_ata. Stays here now — an admin must explicitly
    // release it into revenue_wallet via admin_release_fund_treasury before
    // it counts as recognized platform revenue.
    token::transfer(
        CpiContext::new(
            Token::id(),
            Transfer {
                from: ctx.accounts.user_usdt.to_account_info(),
                to: ctx.accounts.fund_wallet_ata.to_account_info(),
                authority: ctx.accounts.user.to_account_info(),
            },
        ),
        amount,
    )?;

    // 2. commission_bwc_pool -> agent_bwc_treasury, backing the referral
    // commission this deposit generates.
    if commission_bwc > 0 {
        token::transfer(
            CpiContext::new_with_signer(
                Token::id(),
                Transfer {
                    from: ctx.accounts.commission_bwc_pool.to_account_info(),
                    to: ctx.accounts.agent_bwc_treasury_ata.to_account_info(),
                    authority: ctx.accounts.trading_config.to_account_info(),
                },
                &[seeds],
            ),
            commission_bwc,
        )?;
        emit!(CommissionBackingTransferred {
            payer: ctx.accounts.user.key(),
            usdt_amount: amount,
            commission_bwc,
        });
    }

    Ok(())
}
