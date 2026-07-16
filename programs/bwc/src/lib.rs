pub mod constants;
pub mod error;
pub mod events;
pub mod instructions;
pub mod state;

use anchor_lang::prelude::*;

pub use constants::*;
pub use instructions::*;
pub use state::*;

declare_id!("2sqysa92UTRxsjTr2Jbc8t8YdWnr7Lpb3zFLCynQonvN");

#[program]
pub mod bwc {
    use super::*;

    pub fn initialize(ctx: Context<Initialize>, args: InitArgs) -> Result<()> {
        instructions::initialize::handler(ctx, args)
    }

    pub fn lock(ctx: Context<LockTokens>, amount: u64) -> Result<()> {
        instructions::vault::lock(ctx, amount)
    }

    pub fn unlock(ctx: Context<UnlockTokens>, amount: u64) -> Result<()> {
        instructions::vault::unlock(ctx, amount)
    }

    pub fn execute_trade(
        ctx: Context<ExecuteTrade>,
        bwc_amount: u64,
        price_6dp: u64,
    ) -> Result<()> {
        instructions::execute_trade::handler(ctx, bwc_amount, price_6dp)
    }

    pub fn deposit_revenue(ctx: Context<DepositRevenue>, amount: u64) -> Result<()> {
        instructions::revenue::deposit(ctx, amount)
    }

    pub fn split_revenue(ctx: Context<SplitRevenue>, amount: u64) -> Result<()> {
        instructions::revenue::split(ctx, amount)
    }

    pub fn buyback_burn(
        ctx: Context<BuybackBurn>,
        bwc_amount: u64,
        price_6dp: u64,
    ) -> Result<()> {
        instructions::revenue::buyback_burn(ctx, bwc_amount, price_6dp)
    }

    pub fn set_config(ctx: Context<SetConfig>, args: SetConfigArgs) -> Result<()> {
        instructions::governance::set_config(ctx, args)
    }

    pub fn migrate_config(ctx: Context<MigrateConfig>) -> Result<()> {
        instructions::migrate_config::migrate_config(ctx)
    }

    pub fn init_agent_dividend(ctx: Context<InitAgentDividend>) -> Result<()> {
        instructions::init_agent_dividend::init_agent_dividend(ctx)
    }

    pub fn init_agent_reserve(ctx: Context<InitAgentReserve>) -> Result<()> {
        instructions::init_agent_reserve::init_agent_reserve(ctx)
    }

    pub fn mint_agent_reserve(ctx: Context<MintAgentReserve>, amount: u64) -> Result<()> {
        instructions::mint_agent_reserve::mint_agent_reserve(ctx, amount)
    }

    pub fn set_bwc_mint(ctx: Context<SetBwcMint>) -> Result<()> {
        instructions::set_bwc_mint::set_bwc_mint(ctx)
    }

    pub fn close_config_token_account(ctx: Context<CloseConfigTokenAccount>) -> Result<()> {
        instructions::close_config_token_account::close_config_token_account(ctx)
    }

    pub fn init_agent_reward_vault(ctx: Context<InitAgentRewardVault>) -> Result<()> {
        instructions::init_agent_reward_vault::init_agent_reward_vault(ctx)
    }

    pub fn register_agent(ctx: Context<RegisterAgent>, args: RegisterAgentArgs) -> Result<()> {
        instructions::agent_registry::register_agent(ctx, args)
    }

    pub fn set_referral(ctx: Context<SetReferral>, args: SetReferralArgs) -> Result<()> {
        instructions::agent_registry::set_referral(ctx, args)
    }

    pub fn fund_reserve(ctx: Context<FundReserve>, amount: u64) -> Result<()> {
        instructions::agent_registry::fund_reserve(ctx, amount)
    }

    pub fn user_deposit(ctx: Context<UserDeposit>, amount: u64) -> Result<()> {
        instructions::agent_rewards::user_deposit(ctx, amount)
    }

    pub fn buy_bwc(ctx: Context<BuyBwc>, amount: u64) -> Result<()> {
        instructions::agent_rewards::buy_bwc(ctx, amount)
    }

    pub fn claim_dividend(ctx: Context<ClaimDividend>) -> Result<()> {
        instructions::agent_rewards::claim_dividend(ctx)
    }

    pub fn sell_back(ctx: Context<SellBack>, bwc_amount: u64) -> Result<()> {
        instructions::agent_rewards::sell_back(ctx, bwc_amount)
    }

    pub fn admin_drain_revenue(ctx: Context<AdminDrainRevenue>) -> Result<()> {
        instructions::admin_drain_revenue::admin_drain_revenue(ctx)
    }

    pub fn admin_drain_agent_dividend(ctx: Context<AdminDrainAgentDividend>) -> Result<()> {
        instructions::admin_sweep_agent_state::admin_drain_agent_dividend(ctx)
    }

    pub fn admin_sweep_reward_vault(ctx: Context<AdminSweepRewardVault>) -> Result<()> {
        instructions::admin_sweep_agent_state::admin_sweep_reward_vault(ctx)
    }
}
