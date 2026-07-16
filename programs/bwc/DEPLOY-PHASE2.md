# BWC Phase 2 — Deploy Runbook (GATED)

Deploys the reworked `bwc` program (external 8dp mint, USDT 6dp, order-book-only,
70/20/10 buyback-burn) and points the backend at it. **Mainnet runs only on explicit
user go-ahead, after an external audit.**

Spec: `docs/superpowers/specs/2026-06-16-bwc-phase2-external-mint-platform-design.md`
Plan: `docs/superpowers/plans/2026-06-16-bwc-phase2-external-mint-platform.md`

Live mainnet token (Phase 1): BWC mint `FQKTbg862k79rCtfut6fP8ioTw3KHPfFktCBneyLteoU`
(8 decimals, fixed supply, held by `89ujwd5QCdrmE7GSrNeM9xVoC4VCUfYw6CgAWfQw3TPw`).

## 0. Pre-flight (always)

```bash
NO_DNA=1 anchor build
cargo test -p bwc          # 33 LiteSVM tests must pass
cd backend && npm run build && npm test   # 94 tests must pass
```
Do not proceed if anything is red.

## 1. Devnet deploy + integration gate

The mainnet BWC mint **cannot** be used on devnet, so devnet uses a throwaway 8dp test
mint (the `phase2-e2e-devnet.ts` script creates it). The existing devnet program
(`2sqysa92…`, Phase-1) already has a live `["config"]` PDA, so a fresh `initialize`
there would collide — **deploy under a FRESH program id**:

```bash
# fresh program keypair → new program id
solana-keygen new --no-bip39-passphrase -o target/deploy/bwc-keypair.json   # (or a dedicated path)
NEW_ID=$(solana-keygen pubkey target/deploy/bwc-keypair.json)
echo "$NEW_ID"
```
Set this id in **both** places, then rebuild:
- `programs/bwc/src/lib.rs` → `declare_id!("<NEW_ID>")`
- `Anchor.toml` → `[programs.devnet] bwc = "<NEW_ID>"` (and `[programs.localnet]`)

```bash
NO_DNA=1 anchor build                       # IDL + .so now carry NEW_ID
solana balance -u devnet                    # need ~4 SOL to deploy a ~500KB program
NO_DNA=1 anchor deploy --provider.cluster devnet --program-keypair target/deploy/bwc-keypair.json
```

Run the end-to-end integration against it (creates the 8dp test mint + mock USDT,
initializes, then lock → execute_trade → deposit_revenue → auto-split → buyback_burn,
asserting supply shrank and NTA rose):

```bash
cd backend
RPC_URL=<devnet RPC> \
OWNER_KEYPAIR_PATH=~/.config/solana/id.json \
PROGRAM_ID=<NEW_ID> \
  npx tsx scripts/phase2-e2e-devnet.ts
```
Expected: ends with a `PASS` summary and exit 0. Use a dedicated devnet RPC — the public
endpoint rate-limits program deploys and `getProgramAccounts`.

> Note: the `declare_id!` change above is a **devnet-testing** edit. For mainnet, set
> `declare_id!` to the deliberate production program id (a fresh or vanity keypair) — do
> not ship the devnet id. Keep the devnet id change on a throwaway commit or revert it
> before the mainnet build.

## 2. External audit gate

Phase 2 moves real USDT and trades the live BWC token. **Get an external audit of the
reworked program before mainnet.** Do not skip.

## 3. Mainnet deploy (explicit user go-ahead only)

1. Choose the production program id (fresh/vanity keypair); set `declare_id!` +
   `[programs.mainnet]` in `Anchor.toml` to it; `NO_DNA=1 anchor build`.
2. Fund the deployer with enough SOL for a ~500KB program (~4 SOL) on mainnet-beta.
3. `NO_DNA=1 anchor deploy --provider.cluster mainnet --program-keypair <prod program keypair>`.
4. `initialize` with the production accounts/args:
   - `bwc_mint = FQKTbg862k79rCtfut6fP8ioTw3KHPfFktCBneyLteoU`
   - `usdt_mint = Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB` (real USDT, 6dp)
   - `InitArgs { matcher, ops_wallet, agent_wallet }` — **ops_wallet ≠ agent_wallet**
     (init rejects `DuplicateWallet`), matcher = the production matcher key.
   - The program validates `bwc_mint.decimals == 8` and `usdt_mint.decimals == 6`.
5. Verify on-chain: fetch the `["config"]` PDA and confirm owner/matcher/bwc_mint/
   usdt_mint/ops_wallet/agent_wallet/fees are correct; confirm the `["revenue_vault"]`
   USDT token account exists with authority = config.

## 4. Point the backend at mainnet

Set the backend env (the server fails fast at startup if any are missing):
```
PROGRAM_ID=<prod program id>
BWC_MINT=FQKTbg862k79rCtfut6fP8ioTw3KHPfFktCBneyLteoU
USDT_MINT=Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB
RPC_URL=<reliable/paid mainnet RPC>
MATCHER_KEYPAIR_PATH=<matcher key>
```
Then `npm start` and confirm `/api/coin` reports the live supply + NTA.

## 5. Notes / risks

- **Matcher is trusted for pricing** (deck slide 14) — keep the matcher key in an
  HSM/KMS. It can set execution prices/ordering but cannot withdraw funds (settlement
  only moves value between the two parties' locked vaults, capped at what they locked),
  and `buyback_burn` is capped at NTA on-chain.
- **The floor is platform-local.** BWC also trades freely on open DEXs; the `$20M ÷
  supply` floor is only enforced inside this platform's buyback. Reflect that in
  marketing.
- **Distribution is order-book only.** Sellers (incl. the client treasury `89ujwd5…`)
  list BWC via `lock` + sell orders; proceeds land in their locked USDT vault, withdrawn
  via `unlock`. There is no presale/treasury/fund-wallet.
- No `owner_mint`/`set_token_metadata`: the program cannot mint (mint authority is
  revoked) and does not touch token metadata (owned by CTCQ in Phantom).
