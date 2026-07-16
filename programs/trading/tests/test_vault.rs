mod common;

use common::Env;
use solana_keypair::Keypair;
use solana_signer::Signer;

const USDT_ONE: u64 = 1_000_000;

#[test]
fn lock_then_unlock_round_trips_the_full_balance() {
    let mut env = Env::new();
    let user = Keypair::new();
    env.svm.airdrop(&user.pubkey(), 10_000_000_000).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &user.pubkey());
    env.mint_usdt(&user_usdt, 100 * USDT_ONE);

    env.lock(&user, env.usdt_mint, 100 * USDT_ONE).expect("lock");
    let vault = env.locked_vault_pda(&env.usdt_mint.clone(), &user.pubkey());
    assert_eq!(env.token_balance(&vault), 100 * USDT_ONE);
    assert_eq!(env.token_balance(&user_usdt), 0);

    env.unlock(&user, env.usdt_mint, 100 * USDT_ONE).expect("unlock");
    assert_eq!(env.token_balance(&vault), 0);
    assert_eq!(env.token_balance(&user_usdt), 100 * USDT_ONE);
}

#[test]
fn unlock_more_than_locked_fails() {
    let mut env = Env::new();
    let user = Keypair::new();
    env.svm.airdrop(&user.pubkey(), 10_000_000_000).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &user.pubkey());
    env.mint_usdt(&user_usdt, 50 * USDT_ONE);
    env.lock(&user, env.usdt_mint, 50 * USDT_ONE).expect("lock");

    let result = env.unlock(&user, env.usdt_mint, 51 * USDT_ONE);
    common::assert_err(result, "InsufficientLockedBalance");
}

#[test]
fn lock_wrong_mint_fails() {
    let mut env = Env::new();
    let user = Keypair::new();
    env.svm.airdrop(&user.pubkey(), 10_000_000_000).unwrap();
    let other_mint = litesvm_token::CreateMint::new(&mut env.svm, &env.owner.insecure_clone()).decimals(6).send().unwrap();
    let user_other = env.create_ata(&other_mint, &user.pubkey());
    let owner = env.owner.insecure_clone();
    litesvm_token::MintTo::new(&mut env.svm, &owner, &other_mint, &user_other, 10 * USDT_ONE).send().unwrap(); // wrong mint on purpose

    let result = env.lock(&user, other_mint, 10 * USDT_ONE);
    common::assert_err(result, "InvalidMint");
}

#[test]
fn lock_blocked_when_paused_but_unlock_allowed() {
    let mut env = Env::new();
    let user = Keypair::new();
    env.svm.airdrop(&user.pubkey(), 10_000_000_000).unwrap();
    let user_usdt = env.create_ata(&env.usdt_mint.clone(), &user.pubkey());
    env.mint_usdt(&user_usdt, 100 * USDT_ONE);

    // Lock succeeds while unpaused.
    env.lock(&user, env.usdt_mint, 50 * USDT_ONE).expect("lock while unpaused");

    env.pause(true).expect("pause");

    // Further locking is blocked while paused.
    let result = env.lock(&user, env.usdt_mint, 10 * USDT_ONE);
    common::assert_err(result, "Paused");

    // But the user can still exit via unlock.
    env.unlock(&user, env.usdt_mint, 50 * USDT_ONE).expect("unlock still allowed while paused");
    let vault = env.locked_vault_pda(&env.usdt_mint.clone(), &user.pubkey());
    assert_eq!(env.token_balance(&vault), 0);
}
