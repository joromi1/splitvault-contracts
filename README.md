<div align="center">
  <img src="https://raw.githubusercontent.com/splitvault/.github/main/assets/splitvault-mark.svg" alt="SplitVault" width="80" />
  <h1>split-contracts</h1>
</div>

![Rust](https://img.shields.io/badge/Rust-1.93+-orange?logo=rust)
![Soroban SDK](https://img.shields.io/badge/soroban--sdk-28-blueviolet)
![License](https://img.shields.io/badge/license-MIT-green)
![CI](https://github.com/splitvault/split-contracts/actions/workflows/test.yml/badge.svg)

Soroban smart contracts powering **SplitVault** — on-chain invoice & payment splitting on Stellar.

## What It Does

SplitVault lets users create on-chain invoices where multiple payers each owe a share. When all shares are paid, the contract automatically routes USDC to each recipient. If the deadline passes unfunded, contributors are refunded.

**Use cases:** group bills, freelancer team payments, remittances across LATAM and Africa.

## Tech Stack

| Layer | Technology |
|-------|-----------|
| Language | Rust 1.93+ |
| Smart Contract SDK | soroban-sdk 28 |
| Test Runner | `cargo test` |
| Deploy Tool | stellar-cli |
| Network | Stellar Testnet / Mainnet |

## Local Setup

### Prerequisites

- Stable Rust with the `wasm32v1-none` target
- stellar-cli 28.1.0

```bash
# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Install stable Rust and the production WASM target
rustup toolchain install stable --profile minimal --target wasm32v1-none

# Install stellar-cli
cargo install --locked stellar-cli --version 28.1.0
```

### Clone & Build

```bash
git clone https://github.com/splitvault/split-contracts.git
cd split-contracts
stellar contract build --package split
```

The production WASM artifact is written to
`target/wasm32v1-none/release/split.wasm`, matching the deployment workflow.
Soroban SDK 28 contracts must use `wasm32v1-none` and `stellar contract build`.

### Run Tests

Soroban SDK 28 enables spec-shaking v2 codegen by default when invoked through
`stellar contract build`, which can fail or diverge under plain `cargo test`
host builds. CI disables spec-shaking v2 via
`SOROBAN_SDK_BUILD_SYSTEM_SUPPORTS_SPEC_SHAKING_V2=0`; pass the same variable
from a fresh shell to reproduce CI test runs locally:

```bash
SOROBAN_SDK_BUILD_SYSTEM_SUPPORTS_SPEC_SHAKING_V2=0 cargo test --locked --workspace
```

On Windows PowerShell:

```powershell
$env:SOROBAN_SDK_BUILD_SYSTEM_SUPPORTS_SPEC_SHAKING_V2 = "0"
cargo test --locked --workspace
```

### Fuzzing

Run these commands from the repository root with the nightly in
`rust-toolchain.toml`. Keep the standalone `fuzz/Cargo.lock` in sync with
dependency changes. CI uses it for the cache key, checks dependency resolution
with `--locked`, and verifies that fuzzing leaves the file unchanged.

```bash
cargo install --locked --version 0.13.2 cargo-fuzz
cargo check --locked --manifest-path fuzz/Cargo.toml
cargo fuzz run fuzz_create_invoice -- -max_total_time=60
```

### Testnet Deployment

The manually triggered **Deploy to Testnet** workflow uses Stellar CLI
`28.1.0` and logs the installed version. After a successful deployment,
download `testnet-deployment.json` from the run's **testnet-deployment**
artifact. The fields are `network`, `contract_id`, `commit_sha`, and
`wasm_sha256` (the SHA-256 digest of the deployed WASM file).

With `jq` installed, run the offline manifest fixture with
`bash scripts/test-testnet-deployment-manifest.sh`.

## Contract Function Reference

### `create_invoice`

```rust
create_invoice(
    env: Env,
    creator: Address,
    recipients: Vec<Address>,
    amounts: Vec<i128>,
    token: Address,
    deadline: u64,
) -> u64
```

Creates a new invoice. Returns the invoice ID. `amounts[i]` is owed to `recipients[i]`. `deadline` is a Unix timestamp.

### `pay`

```rust
pay(env: Env, payer: Address, invoice_id: u64, amount: i128)
```

Transfers `amount` of the invoice token from `payer` to the contract. Auto-releases if fully funded.

### `release`

```rust
release(env: Env, invoice_id: u64)
```

Routes funds to all recipients. Callable by anyone once fully funded.

### `refund`

```rust
refund(env: Env, invoice_id: u64)
```

Refunds all payers. Callable by anyone after the deadline if not fully funded.

### `get_invoice`

```rust
get_invoice(env: Env, invoice_id: u64) -> Invoice
```

Returns the full invoice struct.

## Recipient-Aligned Vector Ordering

`create_invoice_with_recipients` accepts positional vectors: `amounts`,
`recipient_tokens`, and payout metadata are aligned by index. Index `i` of every
vector describes the same recipient. Callers **must not** reorder one vector
independently when preparing a batched form — reordering `amounts` without
reordering `recipient_tokens` (or vice versa) silently mispairs payouts.

Build the form by pairing each recipient's fields first, then projecting the
pairs into parallel vectors:

```rust
// Two-token example: each recipient keeps its own amount and token.
let pairs = vec![
    (recipient_a, 500_i128, usdc_token),   // index 0
    (recipient_b, 250_i128, eurc_token),   // index 1
];

let recipients: Vec<Address> = pairs.iter().map(|(r, _, _)| *r).collect();
let amounts: Vec<i128> = pairs.iter().map(|(_, a, _)| *a).collect();
let recipient_tokens: Vec<Address> = pairs.iter().map(|(_, _, t)| *t).collect();

let invoice_id = client.create_invoice_with_recipients(
    &creator,
    &recipients,
    &amounts,
    &recipient_tokens,
    &deadline,
);
```

After creation, read the invoice back with `get_invoice` and assert that
`amounts[i]` and `recipient_tokens[i]` still correspond to `recipients[i]`
(e.g. `recipient_token_for(invoice_id, recipient_a) == usdc_token`).

## Factory Deployment to Registry Discovery Handoff

Deploying an invoice contract through the Factory and making it discoverable
through the Registry are **two separate steps**. Deployment alone does not
populate the Registry's discovery list.

### Transaction sequence

1. **Deploy via Factory.** Call `deploy_invoice_contract` on the Factory
   contract. The Factory records the deployed address internally; this is the
   Factory-side source of truth, readable via `get_deployments`.
2. **Register via Registry.** After the deployment transaction succeeds, the
   creator submits a separate registration transaction to the Registry's
   creator-authorized registration path. Only this step adds the address to the
   Registry's discovery list.

### Creator identity

Registry registration is creator-authorized: the registration transaction must
be authorized by the same creator identity that deployed the contract through
the Factory. A client that deploys under one identity and attempts to register
under another will be rejected by the Registry.

### Retry state after a successful deployment

If the Factory deployment succeeds but the Registry registration fails or is
not yet submitted, the deployed address is **not lost**: it remains
recorded in the Factory and discoverable via `get_deployments`. Registration
can be retried later without redeploying the contract — the client should read
the address from `get_deployments` and resubmit the Registry registration
transaction under the creator identity.

### Testing the handoff

Drive the handoff with a Factory fixture and a Registry client: confirm the
deployed address appears in Factory (`get_deployments`) first, and appears in
Registry's discovery list only after the separate creator-authorized
registration transaction.

## Testnet Contract Address

```
PLACEHOLDER — update after deployment
```

## Storage Key Registry

Every storage key the contract uses is serialised to XDR and compared against a committed baseline in `tests/snapshots/storage_keys.json`. The snapshot runs as `cargo test -p split storage_snapshot`.

**Policy:**
- Adding, removing, or changing any storage key will intentionally fail the snapshot test.
- If the change is intentional (e.g. a new feature adds a key, or a migration renames an existing one), update the baseline file by running the test locally, copying the generated XDR into `tests/snapshots/storage_keys.json`, and **including a migration note in the PR description**.
- The test also asserts that **no two keys produce the same XDR** (collision-free).
- Each key entry in the snapshot is labelled by its Rust function name (e.g. `invoice_key`, `rep_key`).

To update the baseline:
```bash
cargo test -p split storage_snapshot 2>&1 | grep -A 999 "EXPECTED (generated)" | tail -n +2 | head -n -1 > tests/snapshots/storage_keys.json
```

## Contributing via Drips Wave

This project participates in the [Drips Wave Program](https://drips.network/wave) by the Stellar Development Foundation. Contributors can earn rewards by completing open issues.

See [CONTRIBUTING.md](./CONTRIBUTING.md) for the full contribution guide.

**Do not start coding until assigned to an issue by a maintainer.**

## Handsoff notes

<!-- handsoff-issue-5 -->
- #5: Missing Authorization for Dynamic Payout Address Modification in `rotate_recipient_address`

<!-- handsoff-issue-6 -->
- #6: Pool Pay Cross-Invoice Limit Bypass for Blocked and Velocity-Capped Payers

<!-- handsoff-issue-63 -->
- #63: Incomplete State Clean-up During Emergency Circuit Breaker Rollbacks

<!-- handsoff-issue-64 -->
- #64: Silent Payout Loss in `reveal_confidential_payment` Due to Omission of Shard Storage

<!-- handsoff-issue-129 -->
- #129: `auto_resolve` Refund Action Iterates Over Unpopulated Payments Vector Stranding Tokens

<!-- handsoff-issue-130 -->
- #130: Anonymous Invoice Mode Storage Key Is Never Set Making Anonymity Queries Always False

<!-- handsoff-issue-131 -->
- #131: Referral Reward Distribution Unimplemented in Release Workflow Leaving Fees Stranded

<!-- handsoff-issue-132 -->
- #132: `set_admin_set` Allows Duplicate Signer Addresses Undermining Multisig Quorum Security

<!-- handsoff-issue-267 -->
- #267: Clamp payer history pages and handle large offsets safely

<!-- handsoff-issue-268 -->
- #268: Apply audit retention limits when appending invoice entries

<!-- handsoff-issue-405 -->
- #405: Expose the current platform and creator volume milestone settings

<!-- handsoff-issue-406 -->
- #406: Expose current Split trusted-caller membership

<!-- handsoff-issue-407 -->
- #407: Emit trusted-caller events only for an effective membership change

<!-- handsoff-issue-412 -->
- #412: Allow a payer to withdraw a pending single-use invoice payment delegation

<!-- handsoff-issue-372 -->
- #372: Provide a supported way to detach the optional dashboard

<!-- handsoff-issue-376 -->
- #376: Verify an escrow blacklist change leaves existing refund rights intact

<!-- handsoff-issue-379 -->
- #379: Describe escrow deposit denomination for assets with different decimals

<!-- handsoff-issue-380 -->
- #380: Assert factory creator limits are isolated and enforced at the threshold

<!-- handsoff-issue-410 -->
- #410: Check non-eligible claim attempts preserve fallback escrow accounting

<!-- handsoff-issue-411 -->
- #411: Verify invoice-level milestone reads after taking a settlement archive

<!-- handsoff-issue-416 -->
- #416: Explain the units and aging of the time-weighted funding rate

<!-- handsoff-issue-418 -->
- #418: Assert fee waiver policy remains independent across Split instances

<!-- handsoff-issue-395 -->
- #395: Validate custom subscription intervals before the first cycle

<!-- handsoff-issue-396 -->
- #396: Explain creation-relative automatic archival and manual archive behavior

<!-- handsoff-issue-408 -->
- #408: Expose address-level invoice creation pause exemptions

<!-- handsoff-issue-409 -->
- #409: Assert channel settlement clears balances and allows a fresh channel

<!-- handsoff-issue-414 -->
- #414: Pin release-tranche accumulator behavior when two tranches unlock together

<!-- handsoff-issue-415 -->
- #415: Add a fee-tier preflight view with the selected threshold

<!-- handsoff-issue-393 -->
- #393: Keep the ratio denominator at its declared width during validation

<!-- handsoff-issue-447 -->
- #447: Preserve submitted appeals when an escrow blacklist request is repeated

<!-- handsoff-issue-426 -->
- #426: Keep the payout lock lookup and its storage identity in one helper

<!-- handsoff-issue-427 -->
- #427: Advance the Split payment root when an accepted payment is recorded

<!-- handsoff-issue-428 -->
- #428: Allow new Split invoices to declare a release approver

<!-- handsoff-issue-433 -->
- #433: Preserve refund preferences when compressing Split payment records

<!-- handsoff-issue-434 -->
- #434: Reconcile payer records when applying a partial Split refund

<!-- handsoff-issue-435 -->
- #435: Use one default minimum recipient count for Split creation and readback

<!-- handsoff-issue-436 -->
- #436: Expose current recipient whitelist membership on Split invoices

<!-- handsoff-issue-394 -->
- #394: Make creator-raised and released volumes preserve token amount precision

<!-- handsoff-issue-384 -->
- #384: Verify factory WASM revocation leaves prior deployment records discoverable

<!-- handsoff-issue-378 -->
- #378: Verify escrow release rejects a second settlement invocation

<!-- handsoff-issue-381 -->
- #381: Verify factory deployment with production Split initialization arguments

<!-- handsoff-issue-367 -->
- #367: Prevent manual renewal from changing the status of a settled invoice

<!-- handsoff-issue-375 -->
- #375: Cover duplicate payer entries in one escrow refund batch

<!-- handsoff-issue-377 -->
- #377: Cover simultaneous escrow liabilities in different token contracts

<!-- handsoff-issue-382 -->
- #382: Look up the deployed factory address from a recorded creator and salt

<!-- handsoff-issue-441 -->
- #441: Publish a terminal Split auction outcome for indexers
