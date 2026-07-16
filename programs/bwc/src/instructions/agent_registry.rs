use anchor_lang::prelude::*;
use anchor_spl::token::{self, Mint, Token, TokenAccount, Transfer};

use crate::{constants::*, error::BwcError, events::*, state::*};

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct RegisterAgentArgs {
    pub agent_authority: Pubkey,
    pub upline: Option<Pubkey>,
}

#[derive(Accounts)]
#[instruction(args: RegisterAgentArgs)]
pub struct RegisterAgent<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    #[account(address = config.bwc_mint)]
    pub bwc_mint: Account<'info, Mint>,

    #[account(
        init,
        payer = authority,
        space = 8 + Agent::INIT_SPACE,
        seeds = [AGENT_SEED, args.agent_authority.as_ref()],
        bump
    )]
    pub agent: Account<'info, Agent>,

    #[account(
        init,
        payer = authority,
        seeds = [AGENT_REWARD_SEED, args.agent_authority.as_ref()],
        bump,
        token::mint = bwc_mint,
        token::authority = config
    )]
    pub reward_vault: Account<'info, TokenAccount>,

    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
}

pub fn register_agent(ctx: Context<RegisterAgent>, args: RegisterAgentArgs) -> Result<()> {
    let config = &ctx.accounts.config;
    require!(
        ctx.accounts.authority.key() == config.owner
            || ctx.accounts.authority.key() == config.matcher,
        BwcError::Unauthorized
    );
    let upline = args.upline.unwrap_or(config.top_agent);
    // The root (the top agent) is allowed to be its own upline; nobody else is.
    if upline == args.agent_authority {
        require_keys_eq!(args.agent_authority, config.top_agent, BwcError::SelfUpline);
    }

    let agent = &mut ctx.accounts.agent;
    agent.authority = args.agent_authority;
    agent.upline = upline;
    agent.bwc_stake = 0;
    agent.reward_debt = 0;
    agent.pending_usdt = 0;
    agent.lifetime_referral_bwc = 0;
    agent.lifetime_dividend_usdt = 0;
    agent.lifetime_soldback_bwc = 0;
    agent.active = true;
    agent.bump = ctx.bumps.agent;

    emit!(AgentRegistered { agent: args.agent_authority, upline });
    Ok(())
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct SetReferralArgs {
    pub user: Pubkey,
    pub closer: Pubkey,
}

#[derive(Accounts)]
#[instruction(args: SetReferralArgs)]
pub struct SetReferral<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    /// Proves the closer is a registered agent.
    #[account(seeds = [AGENT_SEED, args.closer.as_ref()], bump = closer_agent.bump)]
    pub closer_agent: Account<'info, Agent>,

    #[account(
        init,
        payer = authority,
        space = 8 + Referral::INIT_SPACE,
        seeds = [REFERRAL_SEED, args.user.as_ref()],
        bump
    )]
    pub referral: Account<'info, Referral>,

    pub system_program: Program<'info, System>,
}

pub fn set_referral(ctx: Context<SetReferral>, args: SetReferralArgs) -> Result<()> {
    let config = &ctx.accounts.config;
    require!(
        ctx.accounts.authority.key() == config.owner
            || ctx.accounts.authority.key() == config.matcher,
        BwcError::Unauthorized
    );
    require!(ctx.accounts.closer_agent.active, BwcError::AgentInactive);
    let referral = &mut ctx.accounts.referral;
    referral.user = args.user;
    referral.closer = args.closer;
    referral.bump = ctx.bumps.referral;
    emit!(ReferralSet { user: args.user, closer: args.closer });
    Ok(())
}

#[derive(Accounts)]
pub struct FundReserve<'info> {
    #[account(mut)]
    pub funder: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    #[account(mut, seeds = [AGENT_RESERVE_SEED], bump)]
    pub agent_reserve: Box<Account<'info, TokenAccount>>,

    #[account(mut, token::mint = config.bwc_mint, token::authority = funder)]
    pub funder_bwc: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn fund_reserve(ctx: Context<FundReserve>, amount: u64) -> Result<()> {
    require!(amount > 0, BwcError::AmountZero);
    token::transfer(
        CpiContext::new(
            Token::id(),
            Transfer {
                from: ctx.accounts.funder_bwc.to_account_info(),
                to: ctx.accounts.agent_reserve.to_account_info(),
                authority: ctx.accounts.funder.to_account_info(),
            },
        ),
        amount,
    )?;
    ctx.accounts.agent_reserve.reload()?;
    emit!(ReserveFunded {
        amount,
        reserve_balance: ctx.accounts.agent_reserve.amount,
    });
    Ok(())
}
