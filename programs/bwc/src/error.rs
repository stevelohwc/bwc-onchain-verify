use anchor_lang::prelude::*;

#[error_code]
pub enum BwcError {
    #[msg("Trading is paused")]
    Paused,
    #[msg("Signer is not authorized for this action")]
    Unauthorized,
    #[msg("Amount must be greater than zero")]
    AmountZero,
    #[msg("Price must be greater than zero")]
    PriceZero,
    #[msg("Mint is neither BWC nor the quote USDT")]
    InvalidMint,
    #[msg("Amount exceeds the locked vault balance")]
    InsufficientLockedBalance,
    #[msg("Buyer and seller must differ")]
    SelfTrade,
    #[msg("Amount exceeds un-earmarked vault funds")]
    InsufficientBudget,
    #[msg("Cost exceeds the on-chain buyback budget")]
    InsufficientBuybackBudget,
    #[msg("Buyback price exceeds the live NTA")]
    PriceAboveNta,
    #[msg("Token account is not the expected associated token account")]
    InvalidAta,
    #[msg("Arithmetic overflow")]
    MathOverflow,
    #[msg("Fee rate above 100%")]
    FeeTooHigh,
    #[msg("Mint has the wrong number of decimals")]
    WrongDecimals,
    #[msg("ops and agent wallets must differ")]
    DuplicateWallet,
    #[msg("Agent is not registered")]
    AgentNotRegistered,
    #[msg("Agent is not active")]
    AgentInactive,
    #[msg("Agent already registered")]
    AgentAlreadyExists,
    #[msg("Referral already set for this user")]
    ReferralAlreadyExists,
    #[msg("An agent cannot be its own upline")]
    SelfUpline,
    #[msg("Agent reserve has insufficient BWC to fund the reward")]
    InsufficientReserve,
    #[msg("Amount exceeds the agent's BWC stake")]
    InsufficientStake,
    #[msg("Upline account is required for a non-root closer")]
    MissingUpline,
    #[msg("Config account is already the current layout")]
    ConfigAlreadyMigrated,
    #[msg("Config account is not a recognized legacy layout")]
    UnrecognizedConfigLayout,
    #[msg("Token account must be empty before it can be closed")]
    AccountNotEmpty,
}
