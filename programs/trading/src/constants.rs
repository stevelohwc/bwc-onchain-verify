//! Seeds and pure tokenomics math for the trading program. Ported verbatim
//! from `programs/bwc/src/constants.rs` — the underlying token economics are
//! unchanged by the program split, only which program owns which account.

pub const TRADING_CONFIG_SEED: &[u8] = b"trading_config";
pub const REVENUE_VAULT_SEED: &[u8] = b"revenue_wallet";
pub const BUYBACK_VAULT_SEED: &[u8] = b"buyback_wallet";
pub const VAULT_SEED: &[u8] = b"vault";
pub const BWC_SALE_POOL_SEED: &[u8] = b"bwc_sale_pool";
pub const COMMISSION_BWC_POOL_SEED: &[u8] = b"commission_bwc_pool";

/// Historical buy_bwc default ($1.00) — no longer read by buy_bwc, which now
/// prices off the live NTA (`burn_price_6dp`). Kept only because
/// init_bwc_sale_pool still writes it into TradingConfig.bwc_sale_price_6dp,
/// itself kept only for that account's on-chain byte-layout compatibility.
pub const DEFAULT_BWC_SALE_PRICE_6DP: u64 = 1_000_000;

pub const BWC_ONE: u64 = 100_000_000;
pub const USDT_ONE: u64 = 1_000_000;

/// Fixed redeem peg for agent commission sell-back: $1.00 (USDT 6dp per whole
/// BWC). Deliberately not the live NTA burn price — an agent incentive, same
/// as bwc-web's Redeem tab already advertises.
pub const REDEEM_PEG_PRICE_6DP: u64 = USDT_ONE;

/// Fixed USD backing of the whole supply: $20,000,000 in USDT 6dp units.
pub const BACKING_USD_6DP: u128 = 20_000_000 * USDT_ONE as u128;

/// Revenue accumulation that triggers a buyback event: $400,000 (USDT 6dp).
pub const BUYBACK_THRESHOLD: u64 = 400_000 * USDT_ONE;

/// Max number of $400K tranches a single `user_deposit` will auto-split in one tx.
pub const MAX_AUTO_SPLITS: u8 = 5;

/// Default fee rates (bps), burned in BWC. Owner-tunable via `set_trading_config`.
pub const DEFAULT_TRADE_FEE_BPS: u16 = 50;
pub const DEFAULT_CANCEL_FEE_BPS: u16 = 10;

/// USDT cost (6dp) of `bwc_amount` (8dp base units) at `price_6dp`, rounded down.
pub fn usdt_cost(bwc_amount: u64, price_6dp: u64) -> u64 {
    ((bwc_amount as u128 * price_6dp as u128) / BWC_ONE as u128) as u64
}

/// Fee for `amount` at `bps`, rounded down.
pub fn fee_amount(amount: u64, bps: u16) -> u64 {
    ((amount as u128 * bps as u128) / 10_000) as u64
}

/// BWC base units (8dp) purchasable with `usdt_6dp` at `price_6dp` (USDT 6dp
/// per whole BWC), floor-rounded. Inverse of `usdt_cost`. Used for both the
/// buyer's own BWC-out amount and the referral-commission-backing transfer
/// (buy_bwc/user_deposit) — both now price off the same live NTA
/// (`burn_price_6dp`) passed in by the caller.
pub fn bwc_for_usdt(usdt_6dp: u64, price_6dp: u64) -> u64 {
    ((usdt_6dp as u128) * (BWC_ONE as u128) / (price_6dp as u128)) as u64
}

/// Burn price in USDT 6dp per whole BWC: backing ÷ supply.
/// Approaches u64::MAX as supply approaches zero.
pub fn burn_price_6dp(supply_base_units: u64) -> u64 {
    if supply_base_units == 0 {
        return u64::MAX;
    }
    ((BACKING_USD_6DP * BWC_ONE as u128) / supply_base_units as u128) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn price_is_one_dollar_at_initial_supply() {
        assert_eq!(burn_price_6dp(20_000_000 * BWC_ONE), 1_000_000);
    }

    #[test]
    fn price_rises_as_supply_burns() {
        assert_eq!(burn_price_6dp(19_800_000 * BWC_ONE), 1_010_101);
    }

    #[test]
    fn usdt_cost_matches_price() {
        assert_eq!(usdt_cost(BWC_ONE, 1_010_101), 1_010_101);
        assert_eq!(usdt_cost(BWC_ONE / 2, 1_000_000), 500_000);
    }

    #[test]
    fn fee_rounds_down() {
        assert_eq!(fee_amount(1_000_000, 50), 5_000);
        assert_eq!(fee_amount(199, 50), 0);
    }

    #[test]
    fn bwc_for_usdt_converts_at_the_given_price() {
        assert_eq!(bwc_for_usdt(70 * USDT_ONE, USDT_ONE), 70 * BWC_ONE); // $1/BWC -> 1:1
        assert_eq!(bwc_for_usdt(70 * USDT_ONE, 2 * USDT_ONE), 35 * BWC_ONE); // $2/BWC -> half
        assert_eq!(bwc_for_usdt(0, USDT_ONE), 0);
    }
}
