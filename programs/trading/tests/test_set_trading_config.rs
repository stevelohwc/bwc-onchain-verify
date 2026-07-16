mod common;

use common::Env;
use solana_keypair::Keypair;
use solana_signer::Signer;
use trading::state::TradingConfig;

#[test]
fn owner_can_update_fee_rates_and_ops_wallet() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let new_ops = Keypair::new().pubkey();

    env.set_trading_config(&owner, Some(100), Some(20), None, Some(new_ops), None, None)
        .expect("set_trading_config");

    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.trade_fee_bps, 100);
    assert_eq!(config.cancel_fee_bps, 20);
    assert_eq!(config.ops_wallet, new_ops);
}

#[test]
fn non_owner_cannot_update_trading_config() {
    let mut env = Env::new();
    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();

    let result = env.set_trading_config(&attacker, Some(100), None, None, None, None, None);
    common::assert_err(result, "Unauthorized");
}

#[test]
fn fee_above_100_percent_is_rejected() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();

    let result = env.set_trading_config(&owner, Some(10_001), None, None, None, None, None);
    common::assert_err(result, "FeeTooHigh");
}

#[test]
fn owner_can_update_commission_wallet() {
    let mut env = Env::new();
    let owner = env.owner.insecure_clone();
    let new_commission_wallet = Keypair::new().pubkey();

    env.set_trading_config(&owner, None, None, None, None, Some(new_commission_wallet), None)
        .expect("set_trading_config");

    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.commission_wallet, new_commission_wallet);
}
