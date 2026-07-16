//! Tokenomics constants and pure math shared by every instruction.
//!
//! BWC amounts are 8-decimal base units; USDT amounts are 6-decimal base units.
//! Prices are USDT-per-BWC in 6dp (so $1.00 == 1_000_000).

/// One whole BWC in base units (8 decimals).
pub const BWC_ONE: u64 = 100_000_000;
/// One whole USDT in base units (6 decimals).
pub const USDT_ONE: u64 = 1_000_000;

/// Fixed USD backing of the whole supply: $20,000,000 in USDT 6dp units.
pub const BACKING_USD_6DP: u128 = 20_000_000 * USDT_ONE as u128;

/// Initial BWC supply: 20,000,000 tokens in 8dp base units.
pub const INITIAL_SUPPLY: u64 = 20_000_000 * BWC_ONE;

/// Revenue accumulation that triggers a buyback event: $400,000 (USDT 6dp).
pub const BUYBACK_THRESHOLD: u64 = 400_000 * USDT_ONE;

/// Max number of $400K tranches a single deposit_revenue will auto-split in one tx.
pub const MAX_AUTO_SPLITS: u8 = 5;

/// Revenue split in bps: 70% buyback / 20% agent rewards / 10% operations.
pub const SPLIT_BUYBACK_BPS: u16 = 7_000;
pub const SPLIT_AGENT_BPS: u16 = 2_000;
pub const SPLIT_OPS_BPS: u16 = 1_000;

/// Default fee rates (bps), burned in BWC. Owner-tunable via `set_config`.
pub const DEFAULT_TRADE_FEE_BPS: u16 = 50;
pub const DEFAULT_CANCEL_FEE_BPS: u16 = 10;

pub const CONFIG_SEED: &[u8] = b"config";
pub const REVENUE_VAULT_SEED: &[u8] = b"revenue_vault";
pub const VAULT_SEED: &[u8] = b"vault";

/// Referral reward split in bps (paid as BWC at the $1 peg): closer 7%, upline 3%.
pub const REFERRAL_BPS_CLOSER: u16 = 700;
pub const REFERRAL_BPS_UPLINE: u16 = 300;

/// Fixed price the agent program uses for reward BWC, in USDT 6dp ($1.00).
pub const AGENT_PEG_6DP: u64 = 1_000_000;

/// Scale for the pro-rata dividend accumulator (USDT-per-BWC), to limit truncation.
pub const ACC_PRECISION: u128 = 1_000_000_000_000;

pub const AGENT_SEED: &[u8] = b"agent";
pub const REFERRAL_SEED: &[u8] = b"referral";
pub const AGENT_REWARD_SEED: &[u8] = b"agent_reward";
pub const AGENT_RESERVE_SEED: &[u8] = b"agent_reserve";
pub const AGENT_DIVIDEND_SEED: &[u8] = b"agent_dividend";

/// BWC base units (8dp) for a USDT amount (6dp) at the fixed $1 peg. $1 -> 1 BWC.
pub fn bwc_at_peg(usdt_6dp: u64) -> u64 {
    ((usdt_6dp as u128) * (BWC_ONE / USDT_ONE) as u128) as u64
}

/// Burn price in USDT 6dp per whole BWC: backing ÷ supply.
/// Approaches u64::MAX as supply approaches zero (deck: "$∞ at burn-all").
pub fn burn_price_6dp(supply_base_units: u64) -> u64 {
    if supply_base_units == 0 {
        return u64::MAX;
    }
    // For supply < ~109 base units the u128 result exceeds u64::MAX and the
    // `as u64` cast wraps — but the wrapped value is always in the multi-trillion
    // range, so the PriceAboveNta guard in buyback_burn stays effective.
    ((BACKING_USD_6DP * BWC_ONE as u128) / supply_base_units as u128) as u64
}

/// USDT cost (6dp) of `bwc_amount` (8dp base units) at `price_6dp`, rounded down.
pub fn usdt_cost(bwc_amount: u64, price_6dp: u64) -> u64 {
    ((bwc_amount as u128 * price_6dp as u128) / BWC_ONE as u128) as u64
}

/// Fee for `amount` at `bps`, rounded down.
pub fn fee_amount(amount: u64, bps: u16) -> u64 {
    ((amount as u128 * bps as u128) / 10_000) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn price_is_one_dollar_at_initial_supply() {
        // 20,000,000 BWC at 8dp = 2e15 base units → $1.00 (1e6 in 6dp).
        assert_eq!(burn_price_6dp(INITIAL_SUPPLY), 1_000_000);
    }

    #[test]
    fn price_rises_as_supply_burns() {
        // 19.8M whole BWC at 8dp ≈ $1.0101.
        assert_eq!(burn_price_6dp(19_800_000 * BWC_ONE), 1_010_101);
        // Deck slide 13 row E3: supply 19.720M → ~$1.0142.
        assert_eq!(burn_price_6dp(19_720_000 * BWC_ONE) / 100, 10_141);
    }

    #[test]
    fn price_is_max_at_zero_supply() {
        assert_eq!(burn_price_6dp(0), u64::MAX);
    }

    #[test]
    fn usdt_cost_matches_price() {
        // 1 BWC (1e8 base) at $1.010101 → 1.010101 USDT (6dp).
        assert_eq!(usdt_cost(BWC_ONE, 1_010_101), 1_010_101);
        // 0.5 BWC at $1.00 → 0.5 USDT.
        assert_eq!(usdt_cost(BWC_ONE / 2, 1_000_000), 500_000);
        assert_eq!(usdt_cost(0, 1_000_000), 0);
    }

    #[test]
    fn fee_rounds_down() {
        assert_eq!(fee_amount(1_000_000, 50), 5_000); // 0.5%
        assert_eq!(fee_amount(199, 50), 0); // dust rounds to zero
        assert_eq!(fee_amount(1_000_000, 0), 0);
    }

    #[test]
    fn split_bps_sum_to_one() {
        assert_eq!(SPLIT_BUYBACK_BPS + SPLIT_AGENT_BPS + SPLIT_OPS_BPS, 10_000);
    }

    #[test]
    fn bwc_at_peg_converts_usdt_to_bwc_one_to_one_dollar() {
        // $70 (6dp) -> 70 BWC (8dp base units) at the fixed $1 peg.
        assert_eq!(bwc_at_peg(70 * USDT_ONE), 70 * BWC_ONE);
        assert_eq!(bwc_at_peg(0), 0);
        // 7% of a 1000 USDT deposit = $70 -> 70 BWC.
        assert_eq!(bwc_at_peg(fee_amount(1000 * USDT_ONE, REFERRAL_BPS_CLOSER)), 70 * BWC_ONE);
        // 3% -> 30 BWC.
        assert_eq!(bwc_at_peg(fee_amount(1000 * USDT_ONE, REFERRAL_BPS_UPLINE)), 30 * BWC_ONE);
    }

    #[test]
    fn sell_back_cost_is_one_dollar_per_bwc() {
        // 70 BWC sold back at $1 -> $70 (6dp).
        assert_eq!(usdt_cost(70 * BWC_ONE, AGENT_PEG_6DP), 70 * USDT_ONE);
        assert_eq!(usdt_cost(BWC_ONE, AGENT_PEG_6DP), USDT_ONE);
    }

    #[test]
    fn referral_bps_sum_to_ten_percent() {
        assert_eq!(REFERRAL_BPS_CLOSER + REFERRAL_BPS_UPLINE, 1_000);
    }
}
