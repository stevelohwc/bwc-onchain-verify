use anchor_lang::prelude::*;

#[event]
pub struct GovernanceInitialized {
    pub owner: Pubkey,
    pub matcher: Pubkey,
    pub top_agent: Pubkey,
    pub paused: bool,
    pub buyback_bps: u16,
    pub agent_bps: u16,
    pub ops_bps: u16,
    pub commission_bps: Vec<u16>,
    pub trading_program: Pubkey,
}

#[event]
pub struct OwnerSet {
    pub new_owner: Pubkey,
}

#[event]
pub struct GovernanceConfigUpdated {
    pub owner: Pubkey,
    pub matcher: Pubkey,
    pub top_agent: Pubkey,
    pub paused: bool,
    pub trading_program: Pubkey,
}

#[event]
pub struct RevenueSplitUpdated {
    pub buyback_bps: u16,
    pub agent_bps: u16,
    pub ops_bps: u16,
}

#[event]
pub struct CommissionScheduleUpdated {
    pub bps: Vec<u16>,
}
