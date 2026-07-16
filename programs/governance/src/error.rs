use anchor_lang::prelude::*;

#[error_code]
pub enum GovernanceError {
    #[msg("Signer is not authorized for this action")]
    Unauthorized,
    #[msg("Revenue split bps must sum to exactly 10,000 (100%)")]
    InvalidSplitBps,
    #[msg("Commission schedule exceeds the maximum number of levels")]
    ScheduleTooLong,
    #[msg("Commission schedule bps sum exceeds 10,000 (100%)")]
    ScheduleBpsTooHigh,
}
