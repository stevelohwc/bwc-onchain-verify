mod common;

use common::Env;
use governance::state::GovernanceConfig;
use trading::state::TradingConfig;

#[test]
fn initialize_trading_sets_up_config_and_vaults() {
    let env = Env::new();

    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.bwc_mint, env.bwc_mint);
    assert_eq!(config.usdt_mint, env.usdt_mint);
    assert_eq!(config.ops_wallet, env.ops_wallet);
    assert_eq!(config.trade_fee_bps, 50);
    assert_eq!(config.cancel_fee_bps, 10);
    assert_eq!(config.total_burned, 0);
    assert_eq!(config.buyback_budget, 0);
    assert_eq!(config.cumulative_revenue, 0);
    assert_eq!(config.commission_wallet, env.commission_wallet);
    assert_eq!(config.buyback_events, 0);
    assert!(config.bump > 0);

    assert_eq!(env.token_balance(&env.fund_wallet_ata()), 0);
    assert_eq!(env.token_balance(&env.revenue_wallet), 0);
    assert_eq!(env.token_balance(&env.buyback_wallet), 0);

    // governance_config.trading_program is deliberately left at its
    // Pubkey::default() zero value by this harness (and by a fresh
    // initialize_governance call in general) — it only ever gated the
    // now-deleted agent crate's CPI signer check and is not read anywhere
    // in programs/trading/src today. A real deploy wires it via
    // governance::set_governance_config (see
    // backend/scripts/init-trading-redeploy-devnet.ts), but nothing in
    // trading's own on-chain logic depends on it, so this harness doesn't
    // bother.
    let gov: GovernanceConfig = env.account(&env.governance_config);
    assert_eq!(gov.trading_program, solana_pubkey::Pubkey::default());
}
