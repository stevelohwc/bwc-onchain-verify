use anchor_lang::prelude::*;

#[event]
pub struct TradingInitialized {
    pub bwc_mint: Pubkey,
    pub usdt_mint: Pubkey,
    pub fund_wallet: Pubkey,
    pub ops_wallet: Pubkey,
    pub commission_wallet: Pubkey,
    pub agent_bwc_treasury: Pubkey,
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
pub struct TradeExecuted {
    pub buyer: Pubkey,
    pub seller: Pubkey,
    pub price_6dp: u64,
    pub bwc_amount: u64,
    pub usdt_cost: u64,
    pub fee_burned: u64,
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
pub struct TradingConfigUpdated {
    pub trade_fee_bps: u16,
    pub cancel_fee_bps: u16,
    pub fund_wallet: Pubkey,
    pub ops_wallet: Pubkey,
    pub commission_wallet: Pubkey,
    pub agent_bwc_treasury: Pubkey,
}

#[event]
pub struct BwcSalePoolInitialized {
    pub bwc_sale_pool: Pubkey,
    pub bwc_sale_price_6dp: u64,
}

#[event]
pub struct BwcPurchased {
    pub buyer: Pubkey,
    pub usdt_paid: u64,
    pub bwc_received: u64,
    pub price_6dp: u64,
    pub sale_pool_remaining: u64,
}

#[event]
pub struct RevenueDrained {
    pub destination: Pubkey,
    pub amount: u64,
    pub drained_by: Pubkey,
}

#[event]
pub struct CommissionBwcPoolInitialized {
    pub commission_bwc_pool: Pubkey,
}

#[event]
pub struct CommissionBackingTransferred {
    pub payer: Pubkey,
    pub usdt_amount: u64,
    pub commission_bwc: u64,
}

#[event]
pub struct CommissionRedeemed {
    pub agent: Pubkey,
    pub bwc_amount: u64,
    pub usdt_paid: u64,
}

#[event]
pub struct BuybackBalanceMigrated {
    pub buyback_wallet: Pubkey,
    pub amount: u64,
    pub migrated_by: Pubkey,
}
