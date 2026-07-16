use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, TokenAccount, Transfer};

use crate::instructions::revenue_split::do_split;
use crate::{constants::*, error::TradingError, events::RevenueDeposited, state::*};

/// Owner-gated AND Fund-Treasury-gated: sweeps Fund Treasury's entire
/// balance into Revenue Treasury, recognizing it as real platform revenue
/// (cumulative_revenue + RevenueDeposited), then runs the same $400K
/// auto-split loop buy_bwc/user_deposit used to run internally before this
/// instruction existed. This is the deliberate checkpoint where an admin
/// reviews accumulated purchases before they count as revenue eligible for
/// the 70/20/10 split — buy_bwc/user_deposit no longer do this
/// automatically. Fund Treasury is a real externally-owned wallet (not a
/// program PDA), so `fund_wallet_authority` must co-sign alongside the
/// governance owner — this instruction can't move Fund Treasury's money
/// without its own holder's consent. See
/// docs/superpowers/specs/2026-07-04-trading-commission-backing-design.md §4
/// and docs/superpowers/specs/2026-07-04-fund-treasury-wallet-design.md.
#[derive(Accounts)]
pub struct AdminReleaseFundTreasury<'info> {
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

    /// Must be trading_config.fund_wallet — checked in the handler body.
    pub fund_wallet_authority: Signer<'info>,

    /// Fund Treasury's own USDT ATA. Its authority must be
    /// fund_wallet_authority (enforced by the constraint below), and that
    /// signer must in turn be trading_config.fund_wallet (checked in the
    /// handler body) — both checks are needed, since this constraint alone
    /// only proves fund_wallet_authority owns this ATA, not that it's the
    /// SPECIFIC wallet trading_config expects.
    #[account(mut, token::mint = trading_config.usdt_mint, token::authority = fund_wallet_authority)]
    pub fund_wallet_ata: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [REVENUE_VAULT_SEED], bump)]
    pub revenue_wallet: Box<Account<'info, TokenAccount>>,

    /// do_split's buyback-tranche destination — a real account now, not an
    /// in-place earmark. Always passed even for a below-threshold release.
    #[account(mut, seeds = [BUYBACK_VAULT_SEED], bump)]
    pub buyback_wallet: Box<Account<'info, TokenAccount>>,

    /// The ops wallet's USDT ATA (do_split's tranche destination). Must
    /// already exist. Only actually used if this release crosses $400K.
    #[account(mut, token::mint = trading_config.usdt_mint)]
    pub ops_usdt: Box<Account<'info, TokenAccount>>,

    /// The Commission Payout Treasury's USDT ATA (do_split's tranche
    /// destination). Must already exist. Only actually used if this release
    /// crosses $400K.
    #[account(mut, token::mint = trading_config.usdt_mint)]
    pub commission_usdt: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn handler(ctx: Context<AdminReleaseFundTreasury>) -> Result<()> {
    require_keys_eq!(
        ctx.accounts.fund_wallet_authority.key(),
        ctx.accounts.trading_config.fund_wallet,
        TradingError::Unauthorized
    );

    let amount = ctx.accounts.fund_wallet_ata.amount;
    require!(amount > 0, TradingError::AmountZero);

    // Fail fast on wrong ops_usdt/commission_usdt regardless of whether this
    // particular release crosses the $400K auto-split threshold — otherwise
    // a below-threshold release would silently accept wrong destination
    // ATAs (the check inside do_split never runs), and an above-threshold
    // one would only fail deep inside the auto-split loop. Kept byte-for-byte
    // identical to do_split's own copy, which stays as defense-in-depth.
    require_keys_eq!(
        ctx.accounts.ops_usdt.key(),
        anchor_spl::associated_token::get_associated_token_address(
            &ctx.accounts.trading_config.ops_wallet,
            &ctx.accounts.trading_config.usdt_mint
        ),
        TradingError::InvalidAta
    );
    require_keys_eq!(
        ctx.accounts.commission_usdt.key(),
        anchor_spl::associated_token::get_associated_token_address(
            &ctx.accounts.trading_config.commission_wallet,
            &ctx.accounts.trading_config.usdt_mint
        ),
        TradingError::InvalidAta
    );

    // Fund Treasury is a real wallet now, not a program PDA — this transfer
    // needs fund_wallet_authority's own signature, not trading_config's PDA.
    // (trading_config's PDA seeds are still needed below, for the auto-split
    // loop's do_split calls, which move funds already inside revenue_wallet —
    // a program-owned PDA trading_config still signs for directly.)
    token::transfer(
        CpiContext::new(
            Token::id(),
            Transfer {
                from: ctx.accounts.fund_wallet_ata.to_account_info(),
                to: ctx.accounts.revenue_wallet.to_account_info(),
                authority: ctx.accounts.fund_wallet_authority.to_account_info(),
            },
        ),
        amount,
    )?;

    let bump = ctx.accounts.trading_config.bump;
    let seeds: &[&[u8]] = &[TRADING_CONFIG_SEED, &[bump]];

    ctx.accounts.trading_config.cumulative_revenue = ctx
        .accounts
        .trading_config
        .cumulative_revenue
        .checked_add(amount)
        .ok_or(TradingError::MathOverflow)?;
    emit!(RevenueDeposited {
        from: ctx.accounts.owner.key(),
        amount,
        cumulative_revenue: ctx.accounts.trading_config.cumulative_revenue,
    });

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
