use anchor_lang::prelude::*;
use anchor_spl::token::{self, Burn, Mint, MintTo, Token, TokenAccount, Transfer};

use crate::{constants::*, error::BwcError, events::*, state::*};

pub(crate) fn accrue(agent: &mut Agent, acc: u128) -> Result<()> {
    let owed = (agent.bwc_stake as u128)
        .checked_mul(acc)
        .ok_or(BwcError::MathOverflow)?
        / ACC_PRECISION;
    let delta = owed
        .checked_sub(agent.reward_debt)
        .ok_or(BwcError::MathOverflow)?;
    agent.pending_usdt = agent
        .pending_usdt
        .checked_add(delta as u64)
        .ok_or(BwcError::MathOverflow)?;
    agent.reward_debt = owed;
    Ok(())
}

pub(crate) fn checkpoint(agent: &mut Agent, acc: u128) -> Result<()> {
    agent.reward_debt = (agent.bwc_stake as u128)
        .checked_mul(acc)
        .ok_or(BwcError::MathOverflow)?
        / ACC_PRECISION;
    Ok(())
}

#[derive(Accounts)]
pub struct UserDeposit<'info> {
    #[account(mut)]
    pub user: Signer<'info>,

    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    #[account(mut, seeds = [REVENUE_VAULT_SEED], bump)]
    pub revenue_vault: Box<Account<'info, TokenAccount>>,

    #[account(mut, token::mint = config.usdt_mint, token::authority = user)]
    pub user_usdt: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [AGENT_DIVIDEND_SEED], bump)]
    pub agent_dividend: Box<Account<'info, TokenAccount>>,

    #[account(mut, token::mint = config.usdt_mint)]
    pub ops_usdt: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [AGENT_RESERVE_SEED], bump)]
    pub agent_reserve: Box<Account<'info, TokenAccount>>,

    #[account(
        seeds = [REFERRAL_SEED, user.key().as_ref()],
        bump = referral.bump,
        constraint = referral.user == user.key() @ BwcError::AgentNotRegistered
    )]
    pub referral: Box<Account<'info, Referral>>,

    #[account(
        mut,
        seeds = [AGENT_SEED, referral.closer.as_ref()],
        bump = closer_agent.bump
    )]
    pub closer_agent: Box<Account<'info, Agent>>,

    #[account(mut, seeds = [AGENT_REWARD_SEED, referral.closer.as_ref()], bump)]
    pub closer_reward_vault: Box<Account<'info, TokenAccount>>,

    /// Present only when the closer is NOT the root (closer.upline != closer).
    #[account(
        mut,
        seeds = [AGENT_SEED, closer_agent.upline.as_ref()],
        bump = upline_agent.bump
    )]
    pub upline_agent: Option<Box<Account<'info, Agent>>>,

    #[account(
        mut,
        seeds = [AGENT_REWARD_SEED, closer_agent.upline.as_ref()],
        bump
    )]
    pub upline_reward_vault: Option<Box<Account<'info, TokenAccount>>>,

    pub token_program: Program<'info, Token>,
}

pub fn user_deposit(ctx: Context<UserDeposit>, amount: u64) -> Result<()> {
    require!(amount > 0, BwcError::AmountZero);
    require!(ctx.accounts.closer_agent.active, BwcError::AgentInactive);

    // 1. Pull the user's USDT into the revenue vault.
    token::transfer(
        CpiContext::new(
            Token::id(),
            Transfer {
                from: ctx.accounts.user_usdt.to_account_info(),
                to: ctx.accounts.revenue_vault.to_account_info(),
                authority: ctx.accounts.user.to_account_info(),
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
        from: ctx.accounts.user.key(),
        amount,
        cumulative_revenue: ctx.accounts.config.cumulative_revenue,
    });

    // 2. Auto-split every full $400K tranche this deposit pushed past threshold.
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
        crate::instructions::revenue::do_split_for_user(
            &ctx.accounts.revenue_vault,
            &ctx.accounts.agent_dividend,
            &ctx.accounts.ops_usdt,
            &mut ctx.accounts.config,
            BUYBACK_THRESHOLD,
        )?;
        n += 1;
    }

    // 3. Layer 1: referral BWC, fixed $1 peg.
    let closer_bwc = bwc_at_peg(fee_amount(amount, REFERRAL_BPS_CLOSER));
    let upline_bwc = bwc_at_peg(fee_amount(amount, REFERRAL_BPS_UPLINE));
    let acc = ctx.accounts.config.acc_usdt_per_bwc;
    let seeds: &[&[u8]] = &[CONFIG_SEED, &[ctx.accounts.config.bump]];

    let closer_is_root =
        ctx.accounts.closer_agent.upline == ctx.accounts.closer_agent.authority;

    if closer_is_root {
        // closer == upline: credit the full 10% to the closer only.
        require!(ctx.accounts.upline_agent.is_none(), BwcError::SelfUpline);
        let total = closer_bwc
            .checked_add(upline_bwc)
            .ok_or(BwcError::MathOverflow)?;
        require!(
            ctx.accounts.agent_reserve.amount >= total,
            BwcError::InsufficientReserve
        );
        accrue(&mut ctx.accounts.closer_agent, acc)?;
        token::transfer(
            CpiContext::new_with_signer(
                Token::id(),
                Transfer {
                    from: ctx.accounts.agent_reserve.to_account_info(),
                    to: ctx.accounts.closer_reward_vault.to_account_info(),
                    authority: ctx.accounts.config.to_account_info(),
                },
                &[seeds],
            ),
            total,
        )?;
        ctx.accounts.closer_agent.bwc_stake = ctx.accounts.closer_agent.bwc_stake
            .checked_add(total)
            .ok_or(BwcError::MathOverflow)?;
        ctx.accounts.closer_agent.lifetime_referral_bwc = ctx
            .accounts
            .closer_agent
            .lifetime_referral_bwc
            .checked_add(total)
            .ok_or(BwcError::MathOverflow)?;
        checkpoint(&mut ctx.accounts.closer_agent, acc)?;
        ctx.accounts.config.total_agent_bwc = ctx
            .accounts
            .config
            .total_agent_bwc
            .checked_add(total)
            .ok_or(BwcError::MathOverflow)?;
    } else {
        let upline_agent = ctx
            .accounts
            .upline_agent
            .as_mut()
            .ok_or(BwcError::MissingUpline)?;
        let upline_vault = ctx
            .accounts
            .upline_reward_vault
            .as_ref()
            .ok_or(BwcError::MissingUpline)?;
        let total = closer_bwc
            .checked_add(upline_bwc)
            .ok_or(BwcError::MathOverflow)?;
        require!(
            ctx.accounts.agent_reserve.amount >= total,
            BwcError::InsufficientReserve
        );
        // closer
        accrue(&mut ctx.accounts.closer_agent, acc)?;
        token::transfer(
            CpiContext::new_with_signer(
                Token::id(),
                Transfer {
                    from: ctx.accounts.agent_reserve.to_account_info(),
                    to: ctx.accounts.closer_reward_vault.to_account_info(),
                    authority: ctx.accounts.config.to_account_info(),
                },
                &[seeds],
            ),
            closer_bwc,
        )?;
        ctx.accounts.closer_agent.bwc_stake = ctx.accounts.closer_agent.bwc_stake
            .checked_add(closer_bwc)
            .ok_or(BwcError::MathOverflow)?;
        ctx.accounts.closer_agent.lifetime_referral_bwc = ctx
            .accounts
            .closer_agent
            .lifetime_referral_bwc
            .checked_add(closer_bwc)
            .ok_or(BwcError::MathOverflow)?;
        checkpoint(&mut ctx.accounts.closer_agent, acc)?;
        // upline
        accrue(upline_agent, acc)?;
        token::transfer(
            CpiContext::new_with_signer(
                Token::id(),
                Transfer {
                    from: ctx.accounts.agent_reserve.to_account_info(),
                    to: upline_vault.to_account_info(),
                    authority: ctx.accounts.config.to_account_info(),
                },
                &[seeds],
            ),
            upline_bwc,
        )?;
        upline_agent.bwc_stake = upline_agent
            .bwc_stake
            .checked_add(upline_bwc)
            .ok_or(BwcError::MathOverflow)?;
        upline_agent.lifetime_referral_bwc = upline_agent
            .lifetime_referral_bwc
            .checked_add(upline_bwc)
            .ok_or(BwcError::MathOverflow)?;
        checkpoint(upline_agent, acc)?;
        ctx.accounts.config.total_agent_bwc = ctx
            .accounts
            .config
            .total_agent_bwc
            .checked_add(total)
            .ok_or(BwcError::MathOverflow)?;
    }

    emit!(ReferralCredited {
        user: ctx.accounts.user.key(),
        deposit: amount,
        closer: ctx.accounts.closer_agent.authority,
        closer_bwc: if closer_is_root { closer_bwc + upline_bwc } else { closer_bwc },
        upline: ctx.accounts.closer_agent.upline,
        upline_bwc: if closer_is_root { 0 } else { upline_bwc },
    });
    Ok(())
}

#[derive(Accounts)]
pub struct BuyBwc<'info> {
    #[account(mut)]
    pub buyer: Signer<'info>,

    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    #[account(mut, seeds = [REVENUE_VAULT_SEED], bump)]
    pub revenue_vault: Box<Account<'info, TokenAccount>>,

    #[account(mut, token::mint = config.usdt_mint, token::authority = buyer)]
    pub buyer_usdt: Box<Account<'info, TokenAccount>>,

    #[account(mut, address = config.bwc_mint)]
    pub bwc_mint: Box<Account<'info, Mint>>,

    #[account(mut, token::mint = config.bwc_mint, token::authority = buyer)]
    pub buyer_bwc: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [AGENT_DIVIDEND_SEED], bump)]
    pub agent_dividend: Box<Account<'info, TokenAccount>>,

    #[account(mut, token::mint = config.usdt_mint)]
    pub ops_usdt: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [AGENT_RESERVE_SEED], bump)]
    pub agent_reserve: Box<Account<'info, TokenAccount>>,

    #[account(
        seeds = [REFERRAL_SEED, buyer.key().as_ref()],
        bump = referral.bump,
        constraint = referral.user == buyer.key() @ BwcError::AgentNotRegistered
    )]
    pub referral: Box<Account<'info, Referral>>,

    #[account(
        mut,
        seeds = [AGENT_SEED, referral.closer.as_ref()],
        bump = closer_agent.bump
    )]
    pub closer_agent: Box<Account<'info, Agent>>,

    #[account(mut, seeds = [AGENT_REWARD_SEED, referral.closer.as_ref()], bump)]
    pub closer_reward_vault: Box<Account<'info, TokenAccount>>,

    /// Present only when the closer is NOT the root (closer.upline != closer).
    #[account(
        mut,
        seeds = [AGENT_SEED, closer_agent.upline.as_ref()],
        bump = upline_agent.bump
    )]
    pub upline_agent: Option<Box<Account<'info, Agent>>>,

    #[account(
        mut,
        seeds = [AGENT_REWARD_SEED, closer_agent.upline.as_ref()],
        bump
    )]
    pub upline_reward_vault: Option<Box<Account<'info, TokenAccount>>>,

    pub token_program: Program<'info, Token>,
}

/// Investor-facing purchase: USDT in, BWC out at the fixed $1 peg, funded by
/// minting (this devnet mint's authority is Config's own PDA — see
/// `mint_agent_reserve`'s doc comment — so no separate sale pool is needed).
/// Requires an existing referral, same precondition as `user_deposit`; the
/// revenue-funding and referral-crediting steps below are deliberately
/// identical to `user_deposit`'s (see that function's comments for why each
/// step is ordered the way it is) — kept as a parallel copy rather than a
/// shared helper to avoid entangling two Anchor account-context shapes.
pub fn buy_bwc(ctx: Context<BuyBwc>, amount: u64) -> Result<()> {
    require!(!ctx.accounts.config.paused, BwcError::Paused);
    require!(amount > 0, BwcError::AmountZero);
    require!(ctx.accounts.closer_agent.active, BwcError::AgentInactive);

    // 1. buyer -> revenue_vault.
    token::transfer(
        CpiContext::new(
            Token::id(),
            Transfer {
                from: ctx.accounts.buyer_usdt.to_account_info(),
                to: ctx.accounts.revenue_vault.to_account_info(),
                authority: ctx.accounts.buyer.to_account_info(),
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
        from: ctx.accounts.buyer.key(),
        amount,
        cumulative_revenue: ctx.accounts.config.cumulative_revenue,
    });

    // 2. Auto-split every full $400K tranche this purchase pushed past threshold.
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
        crate::instructions::revenue::do_split_for_user(
            &ctx.accounts.revenue_vault,
            &ctx.accounts.agent_dividend,
            &ctx.accounts.ops_usdt,
            &mut ctx.accounts.config,
            BUYBACK_THRESHOLD,
        )?;
        n += 1;
    }

    let seeds: &[&[u8]] = &[CONFIG_SEED, &[ctx.accounts.config.bump]];

    // 3. Mint BWC straight to the buyer at the fixed $1 peg.
    let bwc_out = bwc_at_peg(amount);
    require!(bwc_out > 0, BwcError::AmountZero);
    token::mint_to(
        CpiContext::new_with_signer(
            Token::id(),
            MintTo {
                mint: ctx.accounts.bwc_mint.to_account_info(),
                to: ctx.accounts.buyer_bwc.to_account_info(),
                authority: ctx.accounts.config.to_account_info(),
            },
            &[seeds],
        ),
        bwc_out,
    )?;

    // 4. Referral crediting for the buyer — verbatim copy of `user_deposit`'s
    // step 3 (see that function for the full explanation of the root/non-root
    // split), just off the buyer's purchase amount instead of a deposit.
    let closer_bwc = bwc_at_peg(fee_amount(amount, REFERRAL_BPS_CLOSER));
    let upline_bwc = bwc_at_peg(fee_amount(amount, REFERRAL_BPS_UPLINE));
    let acc = ctx.accounts.config.acc_usdt_per_bwc;

    let closer_is_root = ctx.accounts.closer_agent.upline == ctx.accounts.closer_agent.authority;

    if closer_is_root {
        require!(ctx.accounts.upline_agent.is_none(), BwcError::SelfUpline);
        let total = closer_bwc.checked_add(upline_bwc).ok_or(BwcError::MathOverflow)?;
        require!(ctx.accounts.agent_reserve.amount >= total, BwcError::InsufficientReserve);
        accrue(&mut ctx.accounts.closer_agent, acc)?;
        token::transfer(
            CpiContext::new_with_signer(
                Token::id(),
                Transfer {
                    from: ctx.accounts.agent_reserve.to_account_info(),
                    to: ctx.accounts.closer_reward_vault.to_account_info(),
                    authority: ctx.accounts.config.to_account_info(),
                },
                &[seeds],
            ),
            total,
        )?;
        ctx.accounts.closer_agent.bwc_stake =
            ctx.accounts.closer_agent.bwc_stake.checked_add(total).ok_or(BwcError::MathOverflow)?;
        ctx.accounts.closer_agent.lifetime_referral_bwc = ctx
            .accounts
            .closer_agent
            .lifetime_referral_bwc
            .checked_add(total)
            .ok_or(BwcError::MathOverflow)?;
        checkpoint(&mut ctx.accounts.closer_agent, acc)?;
        ctx.accounts.config.total_agent_bwc =
            ctx.accounts.config.total_agent_bwc.checked_add(total).ok_or(BwcError::MathOverflow)?;
    } else {
        let upline_agent = ctx.accounts.upline_agent.as_mut().ok_or(BwcError::MissingUpline)?;
        let upline_vault = ctx.accounts.upline_reward_vault.as_ref().ok_or(BwcError::MissingUpline)?;
        let total = closer_bwc.checked_add(upline_bwc).ok_or(BwcError::MathOverflow)?;
        require!(ctx.accounts.agent_reserve.amount >= total, BwcError::InsufficientReserve);
        accrue(&mut ctx.accounts.closer_agent, acc)?;
        token::transfer(
            CpiContext::new_with_signer(
                Token::id(),
                Transfer {
                    from: ctx.accounts.agent_reserve.to_account_info(),
                    to: ctx.accounts.closer_reward_vault.to_account_info(),
                    authority: ctx.accounts.config.to_account_info(),
                },
                &[seeds],
            ),
            closer_bwc,
        )?;
        ctx.accounts.closer_agent.bwc_stake =
            ctx.accounts.closer_agent.bwc_stake.checked_add(closer_bwc).ok_or(BwcError::MathOverflow)?;
        ctx.accounts.closer_agent.lifetime_referral_bwc = ctx
            .accounts
            .closer_agent
            .lifetime_referral_bwc
            .checked_add(closer_bwc)
            .ok_or(BwcError::MathOverflow)?;
        checkpoint(&mut ctx.accounts.closer_agent, acc)?;
        accrue(upline_agent, acc)?;
        token::transfer(
            CpiContext::new_with_signer(
                Token::id(),
                Transfer {
                    from: ctx.accounts.agent_reserve.to_account_info(),
                    to: upline_vault.to_account_info(),
                    authority: ctx.accounts.config.to_account_info(),
                },
                &[seeds],
            ),
            upline_bwc,
        )?;
        upline_agent.bwc_stake = upline_agent.bwc_stake.checked_add(upline_bwc).ok_or(BwcError::MathOverflow)?;
        upline_agent.lifetime_referral_bwc =
            upline_agent.lifetime_referral_bwc.checked_add(upline_bwc).ok_or(BwcError::MathOverflow)?;
        checkpoint(upline_agent, acc)?;
        ctx.accounts.config.total_agent_bwc =
            ctx.accounts.config.total_agent_bwc.checked_add(total).ok_or(BwcError::MathOverflow)?;
    }

    emit!(ReferralCredited {
        user: ctx.accounts.buyer.key(),
        deposit: amount,
        closer: ctx.accounts.closer_agent.authority,
        closer_bwc: if closer_is_root { closer_bwc + upline_bwc } else { closer_bwc },
        upline: ctx.accounts.closer_agent.upline,
        upline_bwc: if closer_is_root { 0 } else { upline_bwc },
    });

    emit!(BwcPurchased {
        buyer: ctx.accounts.buyer.key(),
        usdt_paid: amount,
        bwc_received: bwc_out,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct ClaimDividend<'info> {
    pub agent_authority: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    #[account(
        mut,
        seeds = [AGENT_SEED, agent_authority.key().as_ref()],
        bump = agent.bump,
        constraint = agent.authority == agent_authority.key() @ BwcError::Unauthorized
    )]
    pub agent: Box<Account<'info, Agent>>,

    #[account(mut, seeds = [AGENT_DIVIDEND_SEED], bump)]
    pub agent_dividend: Box<Account<'info, TokenAccount>>,

    #[account(mut, token::mint = config.usdt_mint, token::authority = agent_authority)]
    pub agent_usdt: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn claim_dividend(ctx: Context<ClaimDividend>) -> Result<()> {
    let acc = ctx.accounts.config.acc_usdt_per_bwc;
    accrue(&mut ctx.accounts.agent, acc)?;
    let owed = ctx.accounts.agent.pending_usdt;
    require!(owed > 0, BwcError::AmountZero);

    let seeds: &[&[u8]] = &[CONFIG_SEED, &[ctx.accounts.config.bump]];
    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.agent_dividend.to_account_info(),
                to: ctx.accounts.agent_usdt.to_account_info(),
                authority: ctx.accounts.config.to_account_info(),
            },
            &[seeds],
        ),
        owed,
    )?;
    ctx.accounts.agent.pending_usdt = 0;
    ctx.accounts.agent.lifetime_dividend_usdt = ctx
        .accounts
        .agent
        .lifetime_dividend_usdt
        .checked_add(owed)
        .ok_or(BwcError::MathOverflow)?;

    emit!(DividendClaimed {
        agent: ctx.accounts.agent.authority,
        usdt: owed,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct SellBack<'info> {
    pub agent_authority: Signer<'info>,

    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    #[account(mut, address = config.bwc_mint)]
    pub bwc_mint: Box<Account<'info, Mint>>,

    #[account(
        mut,
        seeds = [AGENT_SEED, agent_authority.key().as_ref()],
        bump = agent.bump,
        constraint = agent.authority == agent_authority.key() @ BwcError::Unauthorized
    )]
    pub agent: Box<Account<'info, Agent>>,

    #[account(mut, seeds = [AGENT_REWARD_SEED, agent_authority.key().as_ref()], bump)]
    pub reward_vault: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [REVENUE_VAULT_SEED], bump)]
    pub revenue_vault: Box<Account<'info, TokenAccount>>,

    #[account(mut, token::mint = config.usdt_mint, token::authority = agent_authority)]
    pub agent_usdt: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn sell_back(ctx: Context<SellBack>, bwc_amount: u64) -> Result<()> {
    require!(bwc_amount > 0, BwcError::AmountZero);
    require!(
        bwc_amount <= ctx.accounts.agent.bwc_stake,
        BwcError::InsufficientStake
    );
    // Fixed $1 peg. Trivially <= NTA (which is always >= $1), so the existing
    // NTA cap can never be exceeded by a sell-back.
    require!(
        AGENT_PEG_6DP <= burn_price_6dp(ctx.accounts.bwc_mint.supply),
        BwcError::PriceAboveNta
    );

    let cost = usdt_cost(bwc_amount, AGENT_PEG_6DP);
    require!(cost > 0, BwcError::AmountZero);
    require!(
        cost <= ctx.accounts.config.buyback_budget,
        BwcError::InsufficientBuybackBudget
    );

    // Settle the agent's dividend before changing its stake/weight.
    let acc = ctx.accounts.config.acc_usdt_per_bwc;
    accrue(&mut ctx.accounts.agent, acc)?;

    let seeds: &[&[u8]] = &[CONFIG_SEED, &[ctx.accounts.config.bump]];
    // Pay $1/BWC from the buyback budget (revenue vault).
    token::transfer(
        CpiContext::new_with_signer(
            Token::id(),
            Transfer {
                from: ctx.accounts.revenue_vault.to_account_info(),
                to: ctx.accounts.agent_usdt.to_account_info(),
                authority: ctx.accounts.config.to_account_info(),
            },
            &[seeds],
        ),
        cost,
    )?;
    // Burn the reward BWC.
    token::burn(
        CpiContext::new_with_signer(
            Token::id(),
            Burn {
                mint: ctx.accounts.bwc_mint.to_account_info(),
                from: ctx.accounts.reward_vault.to_account_info(),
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
    config.total_agent_bwc = config
        .total_agent_bwc
        .checked_sub(bwc_amount)
        .ok_or(BwcError::MathOverflow)?;

    let agent = &mut ctx.accounts.agent;
    agent.bwc_stake -= bwc_amount;
    agent.lifetime_soldback_bwc = agent
        .lifetime_soldback_bwc
        .checked_add(bwc_amount)
        .ok_or(BwcError::MathOverflow)?;
    checkpoint(agent, acc)?;

    ctx.accounts.bwc_mint.reload()?;
    let new_supply = ctx.accounts.bwc_mint.supply;
    emit!(AgentSoldBack {
        agent: ctx.accounts.agent.authority,
        bwc_burned: bwc_amount,
        usdt_paid: cost,
        new_supply,
        new_price_6dp: burn_price_6dp(new_supply),
    });
    Ok(())
}
