use anchor_lang::prelude::*;

#[error_code]
pub enum TradingError {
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
    #[msg("Cost exceeds the on-chain buyback budget")]
    InsufficientBuybackBudget,
    #[msg("Amount exceeds the BWC sale pool's balance")]
    InsufficientSalePoolBalance,
    #[msg("Token account is not the expected associated token account")]
    InvalidAta,
    #[msg("Arithmetic overflow")]
    MathOverflow,
    #[msg("Fee rate above 100%")]
    FeeTooHigh,
    #[msg("Mint has the wrong number of decimals")]
    WrongDecimals,
    #[msg("Commission schedule's bps sum exceeds 100%")]
    InvalidCommissionSchedule,
    #[msg("Amount exceeds the commission BWC pool's balance")]
    InsufficientCommissionPoolBalance,
    #[msg("Amount exceeds the Agent BWC Treasury's balance")]
    InsufficientTreasuryBalance,
}
