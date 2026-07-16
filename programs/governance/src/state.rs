use anchor_lang::prelude::*;

/// Global policy/control state. PDA: ["governance"]. No vaults — this program
/// owns no token accounts, only policy pubkeys and the revenue split ratio.
#[account]
#[derive(InitSpace)]
pub struct GovernanceConfig {
    pub owner: Pubkey,
    pub matcher: Pubkey,
    /// Root of the referral tree / default upline for agents with none.
    pub top_agent: Pubkey,
    pub paused: bool,
    /// Revenue split in bps; always sums to 10,000 (enforced by `set_revenue_split`).
    pub buyback_bps: u16,
    pub agent_bps: u16,
    pub ops_bps: u16,
    /// The `trading` program's on-chain address, once deployed (Plan C).
    /// `Pubkey::default()` until the owner sets it via `set_governance_config`.
    /// `agent::credit_referral`/`burn_stake` require a PDA signer derived
    /// under this exact program id — this is what makes those instructions
    /// safe to expose as real cross-program entry points instead of private
    /// in-program functions.
    pub trading_program: Pubkey,
    pub bump: u8,
}

/// Referral commission schedule. `bps[0]` = level 1 (closer), `bps[1]` = level
/// 2 (upline), etc. — length is however many levels are currently configured.
/// PDA: ["commission_schedule"]. Kept separate from `GovernanceConfig` so a
/// schedule-length change (which reallocs this account) never touches the
/// shared config account every other instruction reads.
#[account]
pub struct CommissionSchedule {
    pub bps: Vec<u16>,
    pub bump: u8,
}

impl CommissionSchedule {
    /// On-chain byte size (8-byte discriminator + Borsh body) for a schedule
    /// with `len` levels: discriminator(8) + Vec length prefix(4) + len*u16(2) + bump(1).
    pub fn space_for(len: usize) -> usize {
        8 + 4 + (len * 2) + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_for_accounts_for_discriminator_length_prefix_and_bump() {
        // 2 levels: 8 (disc) + 4 (Vec len prefix) + 2*2 (u16 each) + 1 (bump) = 17.
        assert_eq!(CommissionSchedule::space_for(2), 17);
        assert_eq!(CommissionSchedule::space_for(0), 13);
        assert_eq!(CommissionSchedule::space_for(20), 8 + 4 + 40 + 1);
    }
}
