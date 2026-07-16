use anchor_lang::prelude::*;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token::{self, Burn, Mint, Token, TokenAccount, Transfer};

use crate::{constants::*, error::TradingError, events::*, state::*};

/// Atomically burns `bwc_amount` out of the Agent BWC Treasury and pays the
/// agent `bwc_amount` worth of USDT at the fixed $1 redeem peg, funded from
/// the same buyback_wallet pool buyback_burn draws from.
/// Both halves land in the same transaction — there is no state where the
/// treasury has burned without the agent being paid, or where the agent
/// holds real BWC without the burn having happened. See
/// docs/superpowers/specs/2026-07-09-agent-sellback-redesign-design.md.
#[derive(Accounts)]
pub struct RedeemCommission<'info> {
    /// Agent BWC Treasury's own keypair — the only signer, and fee payer.
    /// Burning from a plain wallet's ATA requires its own signature; no PDA
    /// can authorize this (see TradingConfig.agent_bwc_treasury doc comment).
    #[account(mut, address = trading_config.agent_bwc_treasury)]
    pub treasury: Signer<'info>,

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

    /// CHECK: identity only — whose ATA gets paid. Never a signer.
    pub agent: UncheckedAccount<'info>,

    /// Agent BWC Treasury's own BWC ATA — burned from here. Must already
    /// exist — validated against trading_config.agent_bwc_treasury in the
    /// handler body, same pattern buy_bwc uses for this same account.
    #[account(mut, token::mint = trading_config.bwc_mint)]
    pub treasury_bwc_ata: Box<Account<'info, TokenAccount>>,

    /// CHECK: mint validated via the `associated_token::mint` constraint below.
    #[account(
        init_if_needed,
        payer = treasury,
        associated_token::mint = usdt_mint,
        associated_token::authority = agent
    )]
    pub agent_usdt_ata: Box<Account<'info, TokenAccount>>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
}

pub fn handler(ctx: Context<RedeemCommission>, bwc_amount: u64) -> Result<()> {
    require!(!ctx.accounts.governance_config.paused, TradingError::Paused);
    require!(bwc_amount > 0, TradingError::AmountZero);

    require_keys_eq!(
        ctx.accounts.treasury_bwc_ata.key(),
        anchor_spl::associated_token::get_associated_token_address(
            &ctx.accounts.trading_config.agent_bwc_treasury,
            &ctx.accounts.trading_config.bwc_mint
        ),
        TradingError::InvalidAta
    );
    require!(
        bwc_amount <= ctx.accounts.treasury_bwc_ata.amount,
        TradingError::InsufficientTreasuryBalance
    );

    let cost = usdt_cost(bwc_amount, REDEEM_PEG_PRICE_6DP);
    require!(cost > 0, TradingError::AmountZero);
    require!(
        cost <= ctx.accounts.buyback_wallet.amount,
        TradingError::InsufficientBuybackBudget
    );

    // 1. treasury_bwc_ata burn — authority is the treasury's own signature,
    // not a PDA (agent_bwc_treasury is a plain wallet; see struct doc above).
    token::burn(
        CpiContext::new(
            Token::id(),
            Burn {
                mint: ctx.accounts.bwc_mint.to_account_info(),
                from: ctx.accounts.treasury_bwc_ata.to_account_info(),
                authority: ctx.accounts.treasury.to_account_info(),
            },
        ),
        bwc_amount,
    )?;

    // 2. buyback_wallet -> agent_usdt_ata, PDA-signed like every other
    // trading_config-authorized transfer.
    let bump = ctx.accounts.trading_config.bump;
    let seeds: &[&[u8]] = &[TRADING_CONFIG_SEED, &[bump]];
    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.buyback_wallet.to_account_info(),
                to: ctx.accounts.agent_usdt_ata.to_account_info(),
                authority: ctx.accounts.trading_config.to_account_info(),
            },
            &[seeds],
        ),
        cost,
    )?;

    ctx.accounts.trading_config.total_burned = ctx
        .accounts
        .trading_config
        .total_burned
        .checked_add(bwc_amount)
        .ok_or(TradingError::MathOverflow)?;

    emit!(CommissionRedeemed {
        agent: ctx.accounts.agent.key(),
        bwc_amount,
        usdt_paid: cost,
    });
    Ok(())
}
