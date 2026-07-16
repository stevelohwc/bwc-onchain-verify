mod common;

use anchor_lang::{InstructionData, ToAccountMetas};
use common::Env;
use solana_keypair::Keypair;
use solana_signer::Signer;
use trading::state::TradingConfig;

const USDT_ONE: u64 = 1_000_000;
const BWC_ONE: u64 = 100_000_000;

fn setup(env: &mut Env) {
    env.ensure_split_atas();
    env.ensure_agent_bwc_treasury_ata();
    env.ensure_fund_wallet_ata();
    let owner = env.owner.insecure_clone();
    env.init_bwc_sale_pool(&owner).expect("init_bwc_sale_pool");
    env.fund_sale_pool_direct(1_000 * BWC_ONE);
    env.init_commission_bwc_pool(&owner).expect("init_commission_bwc_pool");
    env.fund_commission_bwc_pool_direct(1_000 * BWC_ONE);
    pad_supply_to_genesis(env, 1_000 * BWC_ONE + 1_000 * BWC_ONE);
}

/// buy_bwc prices off live NTA (backing / supply) now, not a configured
/// rate. Mint the remainder of the ~20M genesis baseline into a throwaway
/// wallet so total supply lands exactly on 20,000,000 * BWC_ONE and NTA
/// settles at a clean $1.00 — matching mainnet, where that supply already
/// exists before any of this runs. `already_minted` is whatever the test
/// has minted elsewhere (pools, etc.) before calling this.
fn pad_supply_to_genesis(env: &mut Env, already_minted: u64) {
    let genesis_supply = 20_000_000 * BWC_ONE;
    let padding = Keypair::new();
    env.svm.airdrop(&padding.pubkey(), 10_000_000_000).unwrap();
    let padding_bwc = env.create_ata(&env.bwc_mint.clone(), &padding.pubkey());
    env.mint_bwc(&padding_bwc, genesis_supply - already_minted);
}

#[test]
fn buy_bwc_at_default_price_gives_one_to_one() {
    let mut env = Env::new();
    setup(&mut env);

    let buyer = Keypair::new();
    env.svm.airdrop(&buyer.pubkey(), 10_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer.pubkey());
    env.mint_usdt(&buyer_usdt, 100 * USDT_ONE);
    let buyer_bwc = env.create_ata(&env.bwc_mint.clone(), &buyer.pubkey());

    env.buy_bwc(&buyer, 100 * USDT_ONE).expect("buy_bwc");

    assert_eq!(env.token_balance(&buyer_bwc), 100 * BWC_ONE);
    assert_eq!(env.token_balance(&buyer_usdt), 0);
    assert_eq!(env.token_balance(&env.bwc_sale_pool_pda()), 900 * BWC_ONE);

    // USDT now stays in fund_wallet — no more automatic pass-through into
    // revenue_wallet/cumulative_revenue. See test_admin_release_fund_treasury.rs.
    assert_eq!(env.token_balance(&env.fund_wallet_ata()), 100 * USDT_ONE);
    assert_eq!(env.token_balance(&env.revenue_wallet), 0);
    let config: TradingConfig = env.account(&env.trading_config);
    assert_eq!(config.cumulative_revenue, 0);

    // 10% of $100 = $10 worth of BWC (at the live ~$1.00 NTA — supply is
    // padded to genesis above) moved into Agent BWC Treasury — unconditional,
    // regardless of whether this buyer has a referrer.
    assert_eq!(env.token_balance(&env.agent_bwc_treasury_ata()), 10 * BWC_ONE);
    assert_eq!(env.token_balance(&env.commission_bwc_pool_pda()), 990 * BWC_ONE);
}

#[test]
fn buy_bwc_prices_at_the_live_nta_not_a_configured_rate() {
    // No admin-settable price exists anymore — buy_bwc always prices off
    // burn_price_6dp(supply). Pad supply to half the ~20M genesis baseline
    // (instead of `setup()`'s full padding) so live NTA lands at $2.00/BWC,
    // and confirm the purchase reflects that.
    let mut env = Env::new();
    env.ensure_split_atas();
    env.ensure_agent_bwc_treasury_ata();
    env.ensure_fund_wallet_ata();
    let owner = env.owner.insecure_clone();
    env.init_bwc_sale_pool(&owner).expect("init_bwc_sale_pool");
    env.fund_sale_pool_direct(1_000 * BWC_ONE);
    env.init_commission_bwc_pool(&owner).expect("init_commission_bwc_pool");
    env.fund_commission_bwc_pool_direct(1_000 * BWC_ONE);
    let padding = Keypair::new();
    env.svm.airdrop(&padding.pubkey(), 10_000_000_000).unwrap();
    let padding_bwc = env.create_ata(&env.bwc_mint.clone(), &padding.pubkey());
    env.mint_bwc(&padding_bwc, 9_998_000 * BWC_ONE); // total supply = 10,000,000 * BWC_ONE -> NTA = $2.00

    let buyer = Keypair::new();
    env.svm.airdrop(&buyer.pubkey(), 10_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer.pubkey());
    env.mint_usdt(&buyer_usdt, 100 * USDT_ONE);
    let buyer_bwc = env.create_ata(&env.bwc_mint.clone(), &buyer.pubkey());

    env.buy_bwc(&buyer, 100 * USDT_ONE).expect("buy_bwc");

    assert_eq!(env.token_balance(&buyer_bwc), 50 * BWC_ONE);
}

#[test]
fn buy_bwc_over_pool_balance_fails() {
    let mut env = Env::new();
    setup(&mut env);

    let buyer = Keypair::new();
    env.svm.airdrop(&buyer.pubkey(), 10_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer.pubkey());
    env.mint_usdt(&buyer_usdt, 2_000 * USDT_ONE);
    env.create_ata(&env.bwc_mint.clone(), &buyer.pubkey());

    let result = env.buy_bwc(&buyer, 2_000 * USDT_ONE);
    common::assert_err(result, "InsufficientSalePoolBalance");
}

#[test]
fn buy_bwc_exact_pool_balance_succeeds() {
    // `setup` funds the pool with exactly 1_000 * BWC_ONE at the default
    // $1.00 price (1:1 BWC-per-USDT). Buying exactly that much USDT worth
    // must succeed and drain the pool to precisely 0 — exercising the `<=`
    // boundary in `bwc_out <= bwc_sale_pool.amount` from the passing side.
    let mut env = Env::new();
    setup(&mut env);

    let buyer = Keypair::new();
    env.svm.airdrop(&buyer.pubkey(), 10_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer.pubkey());
    env.mint_usdt(&buyer_usdt, 1_000 * USDT_ONE);
    let buyer_bwc = env.create_ata(&env.bwc_mint.clone(), &buyer.pubkey());

    env.buy_bwc(&buyer, 1_000 * USDT_ONE).expect("buy_bwc at exact pool balance");

    assert_eq!(env.token_balance(&buyer_bwc), 1_000 * BWC_ONE);
    assert_eq!(env.token_balance(&env.bwc_sale_pool_pda()), 0);
}

#[test]
fn buy_bwc_smallest_reachable_amount_over_pool_balance_fails() {
    // Same boundary as `buy_bwc_exact_pool_balance_succeeds`, from the
    // failing side: requesting more than the pool holds must be rejected,
    // not silently truncated or allowed through.
    //
    // No admin price override exists anymore, so this exercises the boundary
    // at the live $1.00 NTA `setup()` produces: BWC_ONE / price == 100
    // exactly, so bwc_out (= usdt_amount * BWC_ONE / price) is always a
    // multiple of 100 base units — pool_balance + 1 is unreachable via any
    // usdt_amount at this price, so the smallest actually-reachable overage
    // is pool_balance + 100, i.e. one extra USDT base unit.
    let mut env = Env::new();
    setup(&mut env);

    let buyer = Keypair::new();
    env.svm.airdrop(&buyer.pubkey(), 10_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer.pubkey());
    // Pool holds 1_000 * BWC_ONE == 1_000 * USDT_ONE reachable; one more USDT
    // base unit buys 100 more BWC base units, landing exactly one reachable
    // step over the pool's balance.
    let usdt_amount = 1_000 * USDT_ONE + 1;
    env.mint_usdt(&buyer_usdt, usdt_amount);
    env.create_ata(&env.bwc_mint.clone(), &buyer.pubkey());

    let result = env.buy_bwc(&buyer, usdt_amount);
    common::assert_err(result, "InsufficientSalePoolBalance");

    // Full revert: nothing left the pool or the buyer's USDT.
    assert_eq!(env.token_balance(&env.bwc_sale_pool_pda()), 1_000 * BWC_ONE);
    assert_eq!(env.token_balance(&buyer_usdt), usdt_amount);
}

#[test]
fn buy_bwc_zero_amount_fails() {
    let mut env = Env::new();
    setup(&mut env);

    let buyer = Keypair::new();
    env.svm.airdrop(&buyer.pubkey(), 10_000_000_000).unwrap();
    env.create_ata(&env.usdt_mint.clone(), &buyer.pubkey());
    env.create_ata(&env.bwc_mint.clone(), &buyer.pubkey());

    let result = env.buy_bwc(&buyer, 0);
    common::assert_err(result, "AmountZero");
}

#[test]
fn buy_bwc_zero_bwc_out_from_high_price_fails() {
    // Distinct from `buy_bwc_zero_amount_fails`: here `usdt_amount > 0` (so
    // the FIRST `AmountZero` guard on the raw input does not fire), but the
    // live NTA price is high enough that the floor-division computing
    // `bwc_out` rounds down to exactly 0 — only the SECOND `AmountZero`
    // guard (on the computed output) can catch this path.
    //
    // No admin price override exists anymore, so this is driven by supply
    // instead: mint nothing at all (bwc_mint.supply stays 0), which makes
    // burn_price_6dp return its u64::MAX sentinel — an extreme enough price
    // that even the smallest nonzero usdt_amount floors bwc_out to 0.
    let mut env = Env::new();
    env.ensure_split_atas();
    env.ensure_agent_bwc_treasury_ata();
    env.ensure_fund_wallet_ata();
    let owner = env.owner.insecure_clone();
    env.init_bwc_sale_pool(&owner).expect("init_bwc_sale_pool");
    env.init_commission_bwc_pool(&owner).expect("init_commission_bwc_pool");

    let buyer = Keypair::new();
    env.svm.airdrop(&buyer.pubkey(), 10_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer.pubkey());
    env.mint_usdt(&buyer_usdt, 1);
    env.create_ata(&env.bwc_mint.clone(), &buyer.pubkey());

    let result = env.buy_bwc(&buyer, 1);
    common::assert_err(result, "AmountZero");
}

#[test]
fn buy_bwc_blocked_while_paused() {
    let mut env = Env::new();
    setup(&mut env);
    env.pause(true).expect("pause");

    let buyer = Keypair::new();
    env.svm.airdrop(&buyer.pubkey(), 10_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer.pubkey());
    env.mint_usdt(&buyer_usdt, 100 * USDT_ONE);
    env.create_ata(&env.bwc_mint.clone(), &buyer.pubkey());

    let result = env.buy_bwc(&buyer, 100 * USDT_ONE);
    common::assert_err(result, "Paused");
}

#[test]
fn buy_bwc_over_pool_balance_reverts_everything() {
    let mut env = Env::new();
    setup(&mut env);

    let buyer = Keypair::new();
    env.svm.airdrop(&buyer.pubkey(), 10_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer.pubkey());
    env.mint_usdt(&buyer_usdt, 2_000 * USDT_ONE);
    env.create_ata(&env.bwc_mint.clone(), &buyer.pubkey());

    let result = env.buy_bwc(&buyer, 2_000 * USDT_ONE);
    common::assert_err(result, "InsufficientSalePoolBalance");

    // Full revert: the buyer's USDT never left, and nothing moved into
    // fund_wallet or Agent BWC Treasury either.
    assert_eq!(env.token_balance(&buyer_usdt), 2_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.fund_wallet_ata()), 0);
    assert_eq!(env.token_balance(&env.agent_bwc_treasury_ata()), 0);
}

#[test]
fn buy_bwc_fails_when_commission_pool_cant_cover_the_computed_amount() {
    let mut env = Env::new();
    env.ensure_split_atas();
    env.ensure_agent_bwc_treasury_ata();
    env.ensure_fund_wallet_ata();
    let owner = env.owner.insecure_clone();
    env.init_bwc_sale_pool(&owner).expect("init_bwc_sale_pool");
    env.fund_sale_pool_direct(1_000 * BWC_ONE);
    env.init_commission_bwc_pool(&owner).expect("init_commission_bwc_pool");
    // Deliberately underfund: a $1,000 purchase needs 100 BWC of commission
    // backing (10% at the live ~$1.00 NTA below), fund only 50.
    env.fund_commission_bwc_pool_direct(50 * BWC_ONE);
    pad_supply_to_genesis(&mut env, 1_000 * BWC_ONE + 50 * BWC_ONE);

    let buyer = Keypair::new();
    env.svm.airdrop(&buyer.pubkey(), 10_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer.pubkey());
    env.mint_usdt(&buyer_usdt, 1_000 * USDT_ONE);
    env.create_ata(&env.bwc_mint.clone(), &buyer.pubkey());

    let result = env.buy_bwc(&buyer, 1_000 * USDT_ONE);
    common::assert_err(result, "InsufficientCommissionPoolBalance");

    // Full revert: nothing left the buyer's USDT or the sale pool either.
    assert_eq!(env.token_balance(&buyer_usdt), 1_000 * USDT_ONE);
    assert_eq!(env.token_balance(&env.bwc_sale_pool_pda()), 1_000 * BWC_ONE);
}

#[test]
fn buy_bwc_rejects_wrong_agent_bwc_treasury_ata() {
    let mut env = Env::new();
    setup(&mut env);

    let buyer = Keypair::new();
    env.svm.airdrop(&buyer.pubkey(), 10_000_000_000).unwrap();
    let buyer_usdt = env.create_ata(&env.usdt_mint.clone(), &buyer.pubkey());
    env.mint_usdt(&buyer_usdt, 100 * USDT_ONE);
    let buyer_bwc = env.create_ata(&env.bwc_mint.clone(), &buyer.pubkey());

    // Build the instruction by hand with a wrong (attacker-controlled)
    // agent_bwc_treasury_ata instead of using env.buy_bwc()'s helper.
    let wrong_treasury = Keypair::new().pubkey();
    let wrong_ata = env.create_ata(&env.bwc_mint.clone(), &wrong_treasury);
    let accounts = trading::accounts::BuyBwc {
        buyer: buyer.pubkey(),
        governance_config: env.governance_config,
        commission_schedule: common::governance_pda(&[governance::constants::COMMISSION_SCHEDULE_SEED]),
        trading_config: env.trading_config,
        fund_wallet_ata: env.fund_wallet_ata(),
        buyer_usdt,
        commission_bwc_pool: env.commission_bwc_pool_pda(),
        agent_bwc_treasury_ata: wrong_ata,
        bwc_sale_pool: env.bwc_sale_pool_pda(),
        buyer_bwc,
        bwc_mint: env.bwc_mint,
        system_program: anchor_lang::system_program::ID,
        token_program: litesvm_token::TOKEN_ID,
        associated_token_program: anchor_spl::associated_token::ID,
    }
    .to_account_metas(None);
    let ix = anchor_lang::solana_program::instruction::Instruction {
        program_id: trading::id(),
        accounts,
        data: trading::instruction::BuyBwc { usdt_amount: 100 * USDT_ONE }.data(),
    };
    let kp = buyer.insecure_clone();
    let result = env.send(&[ix], &kp, &[]);
    common::assert_err(result, "InvalidAta");
}
