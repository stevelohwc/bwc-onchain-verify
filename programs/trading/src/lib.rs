pub mod constants;
pub mod error;
pub mod events;
pub mod instructions;
pub mod state;

use anchor_lang::prelude::*;

pub use constants::*;
pub use instructions::*;
pub use state::*;

declare_id!("6HFbUtRDXAWTFaRNa3tz99FB68dDazwZ9QtsR9ccKopL");

#[program]
pub mod trading {
    use super::*;

    pub fn initialize_trading(ctx: Context<InitializeTrading>, args: InitTradingArgs) -> Result<()> {
        instructions::initialize::handler(ctx, args)
    }

    pub fn lock(ctx: Context<LockTokens>, amount: u64) -> Result<()> {
        instructions::vault::lock(ctx, amount)
    }

    pub fn unlock(ctx: Context<UnlockTokens>, amount: u64) -> Result<()> {
        instructions::vault::unlock(ctx, amount)
    }

    pub fn user_deposit<'info>(ctx: Context<'info, UserDeposit<'info>>, amount: u64) -> Result<()> {
        instructions::user_deposit::handler(ctx, amount)
    }

    pub fn execute_trade<'info>(
        ctx: Context<'info, ExecuteTrade<'info>>,
        bwc_amount: u64,
        price_6dp: u64,
    ) -> Result<()> {
        instructions::execute_trade::handler(ctx, bwc_amount, price_6dp)
    }

    pub fn buyback_burn<'info>(
        ctx: Context<'info, BuybackBurn<'info>>,
        bwc_amount: u64,
        price_6dp: u64,
    ) -> Result<()> {
        instructions::buyback_burn::handler(ctx, bwc_amount, price_6dp)
    }

    pub fn set_trading_config(ctx: Context<SetTradingConfig>, args: SetTradingConfigArgs) -> Result<()> {
        instructions::set_trading_config::handler(ctx, args)
    }

    pub fn init_bwc_sale_pool(ctx: Context<InitBwcSalePool>) -> Result<()> {
        instructions::init_bwc_sale_pool::handler(ctx)
    }

    pub fn buy_bwc<'info>(ctx: Context<'info, BuyBwc<'info>>, usdt_amount: u64) -> Result<()> {
        instructions::buy_bwc::handler(ctx, usdt_amount)
    }

    pub fn admin_drain_revenue(ctx: Context<AdminDrainRevenue>) -> Result<()> {
        instructions::admin_drain_revenue::handler(ctx)
    }

    pub fn init_commission_bwc_pool(ctx: Context<InitCommissionBwcPool>) -> Result<()> {
        instructions::init_commission_bwc_pool::handler(ctx)
    }

    pub fn deposit_revenue(ctx: Context<DepositRevenue>, amount: u64) -> Result<()> {
        instructions::deposit_revenue::handler(ctx, amount)
    }

    pub fn admin_release_fund_treasury(ctx: Context<AdminReleaseFundTreasury>) -> Result<()> {
        instructions::admin_release_fund_treasury::handler(ctx)
    }

    pub fn redeem_commission(ctx: Context<RedeemCommission>, bwc_amount: u64) -> Result<()> {
        instructions::redeem_commission::handler(ctx, bwc_amount)
    }

    pub fn migrate_buyback_balance(ctx: Context<MigrateBuybackBalance>) -> Result<()> {
        instructions::migrate_buyback_balance::handler(ctx)
    }
}
