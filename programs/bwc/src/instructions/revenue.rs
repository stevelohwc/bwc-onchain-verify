use anchor_lang::prelude::*;
use anchor_spl::associated_token::get_associated_token_address;
use anchor_spl::token::{self, Burn, Mint, Token, TokenAccount, Transfer};

use crate::{constants::*, error::BwcError, events::*, state::*};

/// `agent_dividend` / `ops_usdt` are required on every deposit (even sub-threshold)
/// because a deposit may auto-split; `agent_dividend` is the program dividend PDA
/// and `ops_usdt` is validated as the ops ATA.
#[derive(Accounts)]
pub struct DepositRevenue<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,

    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    #[account(mut, seeds = [REVENUE_VAULT_SEED], bump)]
    pub revenue_vault: Box<Account<'info, TokenAccount>>,

    #[account(mut, token::mint = config.usdt_mint, token::authority = payer)]
    pub payer_usdt: Box<Account<'info, TokenAccount>>,

    /// The program-owned USDT dividend pool (20% tranche lands here).
    #[account(mut, seeds = [AGENT_DIVIDEND_SEED], bump)]
    pub agent_dividend: Box<Account<'info, TokenAccount>>,

    /// The ops wallet's USDT ATA (10% tranche).
    #[account(mut, token::mint = config.usdt_mint)]
    pub ops_usdt: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn deposit(ctx: Context<DepositRevenue>, amount: u64) -> Result<()> {
    require!(amount > 0, BwcError::AmountZero);
    token::transfer(
        CpiContext::new(
            Token::id(),
            Transfer {
                from: ctx.accounts.payer_usdt.to_account_info(),
                to: ctx.accounts.revenue_vault.to_account_info(),
                authority: ctx.accounts.payer.to_account_info(),
            },
        ),
        amount,
    )?;
    ctx.accounts.config.cumulative_revenue = ctx
        .accounts
        .config
        .cumulative_revenue
        .checked_add(amount)
        .ok_or(BwcError::MathOverflow)?;
    emit!(RevenueDeposited {
        from: ctx.accounts.payer.key(),
        amount,
        cumulative_revenue: ctx.accounts.config.cumulative_revenue,
    });

    // Auto-split every full $400K tranche the deposit pushed past the threshold,
    // in this same transaction — no backend trigger needed. Capped for compute.
    let mut n: u8 = 0;
    loop {
        ctx.accounts.revenue_vault.reload()?;
        let unsplit = ctx
            .accounts
            .revenue_vault
            .amount
            .checked_sub(ctx.accounts.config.buyback_budget)
            .ok_or(BwcError::MathOverflow)?;
        if unsplit < BUYBACK_THRESHOLD || n >= MAX_AUTO_SPLITS {
            break;
        }
        do_split(
            &ctx.accounts.revenue_vault,
            &ctx.accounts.agent_dividend,
            &ctx.accounts.ops_usdt,
            &mut ctx.accounts.config,
            BUYBACK_THRESHOLD,
        )?;
        n += 1;
    }
    Ok(())
}

#[derive(Accounts)]
pub struct SplitRevenue<'info> {
    pub authority: Signer<'info>,

    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    #[account(mut, seeds = [REVENUE_VAULT_SEED], bump)]
    pub revenue_vault: Box<Account<'info, TokenAccount>>,

    /// The program-owned USDT dividend pool (20% tranche lands here).
    #[account(mut, seeds = [AGENT_DIVIDEND_SEED], bump)]
    pub agent_dividend: Box<Account<'info, TokenAccount>>,

    /// The ops wallet's USDT ATA (10% tranche).
    #[account(mut, token::mint = config.usdt_mint)]
    pub ops_usdt: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

/// The 70/20/10 split body. The 20% agent tranche is moved into the program
/// `agent_dividend` pool and folded into the dividend accumulator (weighted by
/// total agent BWC). 10% goes to ops; 70% is earmarked as `buyback_budget`.
fn do_split<'info>(
    revenue_vault: &Account<'info, TokenAccount>,
    agent_dividend: &Account<'info, TokenAccount>,
    ops_usdt: &Account<'info, TokenAccount>,
    config: &mut Account<'info, Config>,
    amount: u64,
) -> Result<()> {
    require_keys_eq!(
        ops_usdt.key(),
        get_associated_token_address(&config.ops_wallet, &config.usdt_mint),
        BwcError::InvalidAta
    );

    let agents = fee_amount(amount, SPLIT_AGENT_BPS);
    let ops = fee_amount(amount, SPLIT_OPS_BPS);
    let buyback = amount - agents - ops;

    let bump = config.bump;
    let seeds: &[&[u8]] = &[CONFIG_SEED, &[bump]];
    let config_ai = config.to_account_info();
    for (dest, value) in [
        (agent_dividend.to_account_info(), agents),
        (ops_usdt.to_account_info(), ops),
    ] {
        if value > 0 {
            token::transfer(
                CpiContext::new_with_signer(
                    Token::id(),
                    Transfer {
                        from: revenue_vault.to_account_info(),
                        to: dest,
                        authority: config_ai.clone(),
                    },
                    &[seeds],
                ),
                value,
            )?;
        }
    }

    config.buyback_budget = config
        .buyback_budget
        .checked_add(buyback)
        .ok_or(BwcError::MathOverflow)?;
    config.buyback_events = config
        .buyback_events
        .checked_add(1)
        .ok_or(BwcError::MathOverflow)?;

    // Fold the agent tranche (plus any carried tranche) into the accumulator.
    let dist = (agents as u128)
        .checked_add(config.dividend_carry as u128)
        .ok_or(BwcError::MathOverflow)?;
    if config.total_agent_bwc > 0 {
        let delta = dist
            .checked_mul(ACC_PRECISION)
            .ok_or(BwcError::MathOverflow)?
            / config.total_agent_bwc as u128;
        config.acc_usdt_per_bwc = config
            .acc_usdt_per_bwc
            .checked_add(delta)
            .ok_or(BwcError::MathOverflow)?;
        config.dividend_carry = 0;
    } else {
        config.dividend_carry = u64::try_from(dist).map_err(|_| BwcError::MathOverflow)?;
    }

    emit!(RevenueSplit {
        event_number: config.buyback_events,
        total: amount,
        buyback,
        agents,
        ops,
    });
    emit!(DividendAccrued {
        event_number: config.buyback_events,
        tranche_usdt: agents,
        total_agent_bwc: config.total_agent_bwc,
        acc_usdt_per_bwc: config.acc_usdt_per_bwc,
    });
    Ok(())
}

/// `pub(crate)` shim so `user_deposit` can run the same 70/20/10 split.
pub(crate) fn do_split_for_user<'info>(
    revenue_vault: &Account<'info, TokenAccount>,
    agent_dividend: &Account<'info, TokenAccount>,
    ops_usdt: &Account<'info, TokenAccount>,
    config: &mut Account<'info, Config>,
    amount: u64,
) -> Result<()> {
    do_split(revenue_vault, agent_dividend, ops_usdt, config, amount)
}

/// Enforce the 70/20/10 split on-chain: 20% to agents, 10% to ops,
/// 70% stays in the vault and is earmarked as `buyback_budget`.
pub fn split(ctx: Context<SplitRevenue>, amount: u64) -> Result<()> {
    require!(
        ctx.accounts.authority.key() == ctx.accounts.config.matcher
            || ctx.accounts.authority.key() == ctx.accounts.config.owner,
        BwcError::Unauthorized
    );
    require!(amount > 0, BwcError::AmountZero);
    let unsplit = ctx
        .accounts
        .revenue_vault
        .amount
        .checked_sub(ctx.accounts.config.buyback_budget)
        .ok_or(BwcError::MathOverflow)?;
    require!(amount <= unsplit, BwcError::InsufficientBudget);

    do_split(
        &ctx.accounts.revenue_vault,
        &ctx.accounts.agent_dividend,
        &ctx.accounts.ops_usdt,
        &mut ctx.accounts.config,
        amount,
    )
}

#[derive(Accounts)]
pub struct BuybackBurn<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,

    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    #[account(mut, seeds = [REVENUE_VAULT_SEED], bump)]
    pub revenue_vault: Box<Account<'info, TokenAccount>>,

    #[account(mut, address = config.bwc_mint)]
    pub bwc_mint: Box<Account<'info, Mint>>,

    #[account(address = config.usdt_mint)]
    pub usdt_mint: Box<Account<'info, Mint>>,

    /// CHECK: seller wallet — only used as a vault PDA seed.
    pub seller: UncheckedAccount<'info>,

    #[account(
        mut,
        seeds = [VAULT_SEED, bwc_mint.key().as_ref(), seller.key().as_ref()],
        bump
    )]
    pub seller_bwc_vault: Box<Account<'info, TokenAccount>>,

    #[account(
        init_if_needed,
        payer = authority,
        seeds = [VAULT_SEED, usdt_mint.key().as_ref(), seller.key().as_ref()],
        bump,
        token::mint = usdt_mint,
        token::authority = config
    )]
    pub seller_usdt_vault: Box<Account<'info, TokenAccount>>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
}

/// Buy `bwc_amount` out of a seller's locked vault at the platform-matched
/// price using the earmarked buyback budget, and burn it on the spot —
/// supply decreases, burn price rises. Proceeds land in the seller's
/// locked USDT vault.
pub fn buyback_burn(ctx: Context<BuybackBurn>, bwc_amount: u64, price_6dp: u64) -> Result<()> {
    let config = &ctx.accounts.config;
    require!(
        ctx.accounts.authority.key() == config.matcher
            || ctx.accounts.authority.key() == config.owner,
        BwcError::Unauthorized
    );
    require!(bwc_amount > 0, BwcError::AmountZero);
    require!(price_6dp > 0, BwcError::PriceZero);
    // The buyback never pays above net asset value: backing / live supply. This
    // bounds every burn to the on-chain NTA, so a stale or buggy off-chain order
    // priced above NTA can't drain the revenue vault at a premium.
    require!(
        price_6dp <= burn_price_6dp(ctx.accounts.bwc_mint.supply),
        BwcError::PriceAboveNta
    );
    require!(
        bwc_amount <= ctx.accounts.seller_bwc_vault.amount,
        BwcError::InsufficientLockedBalance
    );

    let cost = usdt_cost(bwc_amount, price_6dp);
    require!(cost > 0, BwcError::AmountZero);
    require!(
        cost <= config.buyback_budget,
        BwcError::InsufficientBuybackBudget
    );

    let seeds: &[&[u8]] = &[CONFIG_SEED, &[config.bump]];
    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.revenue_vault.to_account_info(),
                to: ctx.accounts.seller_usdt_vault.to_account_info(),
                authority: ctx.accounts.config.to_account_info(),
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
                authority: ctx.accounts.config.to_account_info(),
            },
            &[seeds],
        ),
        bwc_amount,
    )?;

    let config = &mut ctx.accounts.config;
    config.buyback_budget -= cost;
    config.total_burned = config
        .total_burned
        .checked_add(bwc_amount)
        .ok_or(BwcError::MathOverflow)?;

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
