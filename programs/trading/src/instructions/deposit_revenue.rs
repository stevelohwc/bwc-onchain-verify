use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, TokenAccount, Transfer};

use crate::instructions::revenue_split::do_split;
use crate::{constants::*, error::TradingError, events::RevenueDeposited, state::*};

/// Permissionless: any signer can deposit USDT straight into Revenue Treasury
/// and trigger the $400K auto-split, all in the same transaction — no second
/// signature needed (unlike admin_release_fund_treasury, which requires
/// fund_wallet_authority because Fund Treasury is a real externally-owned
/// wallet). Mirrors the legacy bwc program's original deposit_revenue. See
/// docs/superpowers/specs/2026-07-08-deposit-revenue-treasury-design.md.
///
/// `amount == 0` is allowed and skips the transfer/cumulative_revenue/event
/// entirely — it's a "check-only" call a keeper bot can send on a timer to
/// run the auto-split loop against whatever unsplit balance already exists,
/// without needing to hold any USDT itself. This closes the gap where funds
/// that reach `revenue_wallet` outside this instruction (e.g. a stray direct
/// transfer to the PDA) would otherwise sit unsplit forever, since nothing
/// on-chain runs on its own just because a balance crosses $400K.
#[derive(Accounts)]
pub struct DepositRevenue<'info> {
    #[account(mut)]
    pub depositor: Signer<'info>,

    #[account(
        seeds = [governance::GOVERNANCE_CONFIG_SEED],
        bump = governance_config.bump,
        seeds::program = governance::ID
    )]
    pub governance_config: Box<Account<'info, governance::state::GovernanceConfig>>,

    #[account(mut, seeds = [TRADING_CONFIG_SEED], bump = trading_config.bump)]
    pub trading_config: Box<Account<'info, TradingConfig>>,

    #[account(mut, token::mint = trading_config.usdt_mint, token::authority = depositor)]
    pub depositor_usdt: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [REVENUE_VAULT_SEED], bump)]
    pub revenue_wallet: Box<Account<'info, TokenAccount>>,

    /// do_split's buyback-tranche destination — a real account now, not an
    /// in-place earmark. Always passed even for a below-threshold deposit,
    /// same as ops_usdt/commission_usdt below.
    #[account(mut, seeds = [BUYBACK_VAULT_SEED], bump)]
    pub buyback_wallet: Box<Account<'info, TokenAccount>>,

    /// The ops wallet's USDT ATA (do_split's tranche destination). Must
    /// already exist. Only actually used if this deposit crosses $400K.
    #[account(mut, token::mint = trading_config.usdt_mint)]
    pub ops_usdt: Box<Account<'info, TokenAccount>>,

    /// The Commission Payout Treasury's USDT ATA (do_split's tranche
    /// destination). Must already exist. Only actually used if this deposit
    /// crosses $400K.
    #[account(mut, token::mint = trading_config.usdt_mint)]
    pub commission_usdt: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn handler(ctx: Context<DepositRevenue>, amount: u64) -> Result<()> {
    require!(!ctx.accounts.governance_config.paused, TradingError::Paused);

    if amount > 0 {
        // depositor -> revenue_wallet directly (depositor's own signature — a
        // destination needs no authority to receive a transfer).
        token::transfer(
            CpiContext::new(
                Token::id(),
                Transfer {
                    from: ctx.accounts.depositor_usdt.to_account_info(),
                    to: ctx.accounts.revenue_wallet.to_account_info(),
                    authority: ctx.accounts.depositor.to_account_info(),
                },
            ),
            amount,
        )?;

        ctx.accounts.trading_config.cumulative_revenue = ctx
            .accounts
            .trading_config
            .cumulative_revenue
            .checked_add(amount)
            .ok_or(TradingError::MathOverflow)?;
        emit!(RevenueDeposited {
            from: ctx.accounts.depositor.key(),
            amount,
            cumulative_revenue: ctx.accounts.trading_config.cumulative_revenue,
        });
    }

    // Auto-split every full $400K tranche now unsplit — either this deposit
    // pushed the balance past the threshold, or (amount == 0) a keeper is
    // just checking whether a balance that arrived some other way already
    // qualifies. Mirrors admin_release_fund_treasury's loop exactly. Every
    // tranche (ops/agents/buyback) now physically leaves revenue_wallet in
    // do_split, so its own remaining balance IS the unsplit amount — no more
    // subtracting buyback_budget (frozen at 0, see state.rs).
    let mut n: u8 = 0;
    loop {
        ctx.accounts.revenue_wallet.reload()?;
        let unsplit = ctx.accounts.revenue_wallet.amount;
        if unsplit < BUYBACK_THRESHOLD || n >= MAX_AUTO_SPLITS {
            break;
        }
        do_split(
            &ctx.accounts.revenue_wallet,
            &ctx.accounts.ops_usdt,
            &ctx.accounts.commission_usdt,
            &ctx.accounts.buyback_wallet,
            &mut ctx.accounts.trading_config,
            &ctx.accounts.governance_config,
            BUYBACK_THRESHOLD,
        )?;
        n += 1;
    }

    Ok(())
}
