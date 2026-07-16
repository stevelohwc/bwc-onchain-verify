use anchor_lang::prelude::*;

/// Global governance + accounting. PDA: ["config"].
#[account]
#[derive(InitSpace)]
pub struct Config {
    pub owner: Pubkey,
    /// Platform key allowed to settle trades and run buybacks.
    pub matcher: Pubkey,
    pub bwc_mint: Pubkey,
    pub usdt_mint: Pubkey,
    /// Receives the 10% operations tranche.
    pub ops_wallet: Pubkey,
    /// Receives the 20% agent-rewards tranche.
    pub agent_wallet: Pubkey,
    pub trade_fee_bps: u16,
    pub cancel_fee_bps: u16,
    pub paused: bool,
    /// BWC base units burned so far (fees + buybacks).
    pub total_burned: u64,
    /// USDT in the revenue vault earmarked for buybacks (the 70% tranche).
    pub buyback_budget: u64,
    /// Total USDT ever deposited into the revenue vault.
    pub cumulative_revenue: u64,
    /// Number of `split_revenue` events executed (the deck's E-counter).
    pub buyback_events: u32,
    /// Owner-settable root of the referral tree and default upline.
    pub top_agent: Pubkey,
    /// MasterChef-style dividend accumulator: scaled USDT owed per 1 BWC staked.
    pub acc_usdt_per_bwc: u128,
    /// Sum of every agent's current BWC stake (the dividend-weight denominator).
    pub total_agent_bwc: u64,
    /// 20% tranche received while `total_agent_bwc == 0`, applied at the next event.
    pub dividend_carry: u64,
    pub bump: u8,
}

/// A node in the referral tree. PDA: ["agent", authority].
#[account]
#[derive(InitSpace)]
pub struct Agent {
    /// The agent's wallet.
    pub authority: Pubkey,
    /// This agent's upline (another agent's authority, or `Config.top_agent`).
    pub upline: Pubkey,
    /// Current locked reward BWC (mirrors the agent's reward vault).
    pub bwc_stake: u64,
    /// Dividend accumulator checkpoint (scaled USDT).
    pub reward_debt: u128,
    /// Settled-but-unclaimed dividend, in USDT 6dp.
    pub pending_usdt: u64,
    pub lifetime_referral_bwc: u64,
    pub lifetime_dividend_usdt: u64,
    pub lifetime_soldback_bwc: u64,
    pub active: bool,
    pub bump: u8,
}

/// Maps a depositing user to the agent who closed them. PDA: ["referral", user].
#[account]
#[derive(InitSpace)]
pub struct Referral {
    pub user: Pubkey,
    pub closer: Pubkey,
    pub bump: u8,
}
