use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, TokenAccount, Transfer};

use crate::{constants::*, error::TradingError, events::RevenueSplit, state::*};

/// The 70/20/10 (governed, not hardcoded) split body, shared by every
/// instruction that generates platform revenue (`user_deposit`, `buy_bwc`).
/// All three tranches now physically leave `revenue_wallet` immediately:
/// `ops`/`agents` to their named destination wallets, `buyback` to its own
/// `buyback_wallet` PDA (previously an in-place `buyback_budget` earmark).
/// See docs/superpowers/specs/2026-07-13-buyback-treasury-separation-design.md.
pub(crate) fn do_split<'info>(
    revenue_wallet: &Account<'info, TokenAccount>,
    ops_usdt: &Account<'info, TokenAccount>,
    commission_usdt: &Account<'info, TokenAccount>,
    buyback_wallet: &Account<'info, TokenAccount>,
    trading_config: &mut Account<'info, TradingConfig>,
    governance_config: &governance::state::GovernanceConfig,
    amount: u64,
) -> Result<()> {
    require_keys_eq!(
        ops_usdt.key(),
        anchor_spl::associated_token::get_associated_token_address(
            &trading_config.ops_wallet,
            &trading_config.usdt_mint
        ),
        TradingError::InvalidAta
    );
    require_keys_eq!(
        commission_usdt.key(),
        anchor_spl::associated_token::get_associated_token_address(
            &trading_config.commission_wallet,
            &trading_config.usdt_mint
        ),
        TradingError::InvalidAta
    );

    let agents = fee_amount(amount, governance_config.agent_bps);
    let ops = fee_amount(amount, governance_config.ops_bps);
    let buyback = amount - agents - ops;

    let bump = trading_config.bump;
    let seeds: &[&[u8]] = &[TRADING_CONFIG_SEED, &[bump]];

    if ops > 0 {
        token::transfer(
            CpiContext::new_with_signer(
                Token::id(),
                Transfer {
                    from: revenue_wallet.to_account_info(),
                    to: ops_usdt.to_account_info(),
                    authority: trading_config.to_account_info(),
                },
                &[seeds],
            ),
            ops,
        )?;
    }

    if agents > 0 {
        token::transfer(
            CpiContext::new_with_signer(
                Token::id(),
                Transfer {
                    from: revenue_wallet.to_account_info(),
                    to: commission_usdt.to_account_info(),
                    authority: trading_config.to_account_info(),
                },
                &[seeds],
            ),
            agents,
        )?;
    }

    if buyback > 0 {
        token::transfer(
            CpiContext::new_with_signer(
                Token::id(),
                Transfer {
                    from: revenue_wallet.to_account_info(),
                    to: buyback_wallet.to_account_info(),
                    authority: trading_config.to_account_info(),
                },
                &[seeds],
            ),
            buyback,
        )?;
    }

    trading_config.buyback_events = trading_config
        .buyback_events
        .checked_add(1)
        .ok_or(TradingError::MathOverflow)?;

    emit!(RevenueSplit {
        event_number: trading_config.buyback_events,
        total: amount,
        buyback,
        agents,
        ops,
    });
    Ok(())
}
