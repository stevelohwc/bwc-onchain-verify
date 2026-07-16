pub const GOVERNANCE_CONFIG_SEED: &[u8] = b"governance";
pub const COMMISSION_SCHEDULE_SEED: &[u8] = b"commission_schedule";

/// Today's rates at deploy time: closer 7%, upline 3%. Governed after this —
/// changeable via `set_commission_schedule`, never hardcoded again.
pub const INITIAL_COMMISSION_BPS: [u16; 2] = [700, 300];

/// Today's split at deploy time: 70% buyback / 20% agents / 10% ops.
pub const INITIAL_BUYBACK_BPS: u16 = 7_000;
pub const INITIAL_AGENT_BPS: u16 = 2_000;
pub const INITIAL_OPS_BPS: u16 = 1_000;

/// Sanity ceiling on schedule length — not a product limit, just guards
/// against an operator mistake producing a schedule no trade instruction
/// could actually resolve (each level needs 2 accounts at credit time).
pub const MAX_COMMISSION_LEVELS: usize = 20;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_split_sums_to_ten_thousand_bps() {
        assert_eq!(INITIAL_BUYBACK_BPS + INITIAL_AGENT_BPS + INITIAL_OPS_BPS, 10_000);
    }

    #[test]
    fn initial_commission_matches_todays_live_rates() {
        assert_eq!(INITIAL_COMMISSION_BPS, [700, 300]);
    }
}
