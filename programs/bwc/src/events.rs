use anchor_lang::prelude::*;

#[event]
pub struct Initialized {
    pub bwc_mint: Pubkey,
    pub usdt_mint: Pubkey,
    pub supply: u64,
}

#[event]
pub struct Locked {
    pub user: Pubkey,
    pub mint: Pubkey,
    pub amount: u64,
    pub locked_balance: u64,
}

#[event]
pub struct Unlocked {
    pub user: Pubkey,
    pub mint: Pubkey,
    pub amount: u64,
    pub locked_balance: u64,
}

#[event]
pub struct TradeExecuted {
    pub buyer: Pubkey,
    pub seller: Pubkey,
    pub price_6dp: u64,
    pub bwc_amount: u64,
    pub usdt_cost: u64,
    pub fee_burned: u64,
}

#[event]
pub struct RevenueDeposited {
    pub from: Pubkey,
    pub amount: u64,
    pub cumulative_revenue: u64,
}

#[event]
pub struct RevenueSplit {
    pub event_number: u32,
    pub total: u64,
    pub buyback: u64,
    pub agents: u64,
    pub ops: u64,
}

#[event]
pub struct BuybackBurned {
    pub seller: Pubkey,
    pub usdt_cost: u64,
    pub bwc_burned: u64,
    pub new_supply: u64,
    pub new_price_6dp: u64,
}

#[event]
pub struct ConfigUpdated {
    pub matcher: Pubkey,
    pub trade_fee_bps: u16,
    pub cancel_fee_bps: u16,
    pub paused: bool,
}

#[event]
pub struct AgentRegistered {
    pub agent: Pubkey,
    pub upline: Pubkey,
}

#[event]
pub struct TopAgentSet {
    pub top_agent: Pubkey,
}

#[event]
pub struct ReferralSet {
    pub user: Pubkey,
    pub closer: Pubkey,
}

#[event]
pub struct ReserveFunded {
    pub amount: u64,
    pub reserve_balance: u64,
}

#[event]
pub struct ReferralCredited {
    pub user: Pubkey,
    pub deposit: u64,
    pub closer: Pubkey,
    pub closer_bwc: u64,
    pub upline: Pubkey,
    pub upline_bwc: u64,
}

#[event]
pub struct BwcPurchased {
    pub buyer: Pubkey,
    pub usdt_paid: u64,
    pub bwc_received: u64,
}

#[event]
pub struct DividendAccrued {
    pub event_number: u32,
    pub tranche_usdt: u64,
    pub total_agent_bwc: u64,
    pub acc_usdt_per_bwc: u128,
}

#[event]
pub struct DividendClaimed {
    pub agent: Pubkey,
    pub usdt: u64,
}

#[event]
pub struct AgentSoldBack {
    pub agent: Pubkey,
    pub bwc_burned: u64,
    pub usdt_paid: u64,
    pub new_supply: u64,
    pub new_price_6dp: u64,
}

#[event]
pub struct RevenueDrained {
    pub destination: Pubkey,
    pub amount: u64,
    pub drained_by: Pubkey,
}

#[event]
pub struct AgentDividendDrained {
    pub destination: Pubkey,
    pub amount: u64,
    pub drained_by: Pubkey,
}

#[event]
pub struct RewardVaultSwept {
    pub agent: Pubkey,
    pub destination: Pubkey,
    pub amount: u64,
    pub swept_by: Pubkey,
}
