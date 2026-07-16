use anchor_lang::prelude::*;

/// Trading-owned config: mint refs, wallet destinations, fee rates, and
/// running accounting counters. Owner/matcher/paused/revenue-split-bps all
/// live in `governance::GovernanceConfig` instead — cross-program read, not
/// duplicated here. PDA: ["trading_config"].
#[account]
#[derive(InitSpace)]
pub struct TradingConfig {
    pub bwc_mint: Pubkey,
    pub usdt_mint: Pubkey,
    /// Plain wallet (not a program-owned PDA) that receives investor USDT
    /// from buy_bwc/user_deposit. Releasing it into Revenue Treasury
    /// requires THIS wallet's own signature (see
    /// admin_release_fund_treasury's `fund_wallet_authority` account) —
    /// unlike revenue_wallet/bwc_sale_pool/commission_bwc_pool, which
    /// trading_config's PDA still owns and can sign for directly. See
    /// docs/superpowers/specs/2026-07-04-fund-treasury-wallet-design.md.
    pub fund_wallet: Pubkey,
    /// Receives the governed ops-tranche split of every auto-split event.
    pub ops_wallet: Pubkey,
    /// Receives the governed agent-tranche split of every auto-split event —
    /// the "Commission Payout Treasury" in the admin dashboard (funds the
    /// periodic dividend cron; see
    /// docs/superpowers/specs/2026-07-04-remove-onchain-agent-design.md §6 and
    /// docs/superpowers/specs/2026-07-04-trading-commission-backing-design.md §2
    /// for why it's no longer just called "commission treasury" — that name now
    /// belongs to `commission_bwc_pool` below). Same "plain destination account,
    /// not a program-owned PDA" pattern as `ops_wallet` — this program only ever
    /// transfers TO it, never reads its balance or signs on its behalf.
    pub commission_wallet: Pubkey,
    /// Plain wallet (not a program-owned PDA — this program only ever
    /// transfers TO it) that receives real BWC backing referral commission on
    /// every buy_bwc/user_deposit call — the "Agent BWC Treasury" in the admin
    /// dashboard. See
    /// docs/superpowers/specs/2026-07-04-trading-commission-backing-design.md §2/§3.
    pub agent_bwc_treasury: Pubkey,
    pub trade_fee_bps: u16,
    pub cancel_fee_bps: u16,
    /// BWC base units burned so far (trade fees + buybacks).
    pub total_burned: u64,
    /// Deprecated: kept only for `TradingConfig`'s on-chain byte-layout
    /// compatibility (same precedent as `bwc_sale_price_6dp` below) — the
    /// buyback tranche now lives as a real balance in its own `buyback_wallet`
    /// PDA (see constants::BUYBACK_VAULT_SEED), not an in-place earmark here.
    /// No longer written by `do_split`; only ever read once more by the
    /// one-time `migrate_buyback_balance` instruction, which zeroes it. See
    /// docs/superpowers/specs/2026-07-13-buyback-treasury-separation-design.md.
    pub buyback_budget: u64,
    /// Total USDT ever deposited via `user_deposit`/`buy_bwc`.
    pub cumulative_revenue: u64,
    /// Number of `do_split` events executed.
    pub buyback_events: u32,
    /// Vestigial: `buy_bwc` no longer reads this — it prices off the live
    /// NTA (`burn_price_6dp`) instead. Kept solely so this account's
    /// on-chain byte layout doesn't change (a live, funded staging account
    /// already has this field). No longer settable via set_trading_config.
    pub bwc_sale_price_6dp: u64,
    pub bump: u8,
}
