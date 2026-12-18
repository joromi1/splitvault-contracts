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

```bash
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

## Payer-Specific Disputes

Payer-raised disputes are a separate workflow from arbiter disputes. A payer
dispute is recorded against the invoice and the payer who raised it; it is not
an arbiter dispute record and must not be queried or resolved through the
arbiter dispute flow.

### Record queried

Integrators should query the payer dispute record for the invoice (the record
returned by the payer-dispute getter for the given `invoice_id`). The record
identifies the invoice, the payer who raised the claim, the disputed amount,
the current status, and the expiry information derived from the configured
expiry units. Arbiter dispute records are keyed and queried independently and
are not a substitute for this record.

### Who can invoke transitions

- `raise_payer_dispute` — callable only by the payer raising the claim (the
  payer must authorize the call). It opens the payer dispute record for the
  invoice.
- `resolve_payer_dispute` — callable by the authorized resolver for the
  dispute (the contract's dispute resolver / admin path), which closes the
  record with a resolution outcome.
- `expire_dispute` — callable by anyone once the dispute's expiry has elapsed;
  it transitions an open dispute to the expired state.

### Expiry units

The dispute expiry configuration is expressed in the contract's configured
expiry units (the same unit used by the contract's dispute expiry setting).
The expiry deadline for a payer dispute is computed from the dispute's opening
timestamp plus the configured expiry value, interpreted in those units. When
`expire_dispute` is invoked after that deadline, the dispute is marked expired;
before the deadline the call is rejected. Integrators should read the
configured expiry value and unit from the contract rather than assuming
seconds.

## Admin Multisig Action Queue

In addition to the direct pause and timelock entry points, the Split contract
exposes a separate multisig action queue for administrative changes. Clients
should use this queue when an admin action must be confirmed by multiple
authorized signers before it takes effect.

### Supported actions

Actions are proposed as an `AdminAction` value and are identified by an
action ID derived from the proposal contents (the action kind and its
parameters). The queue supports the administrative operations exposed by the
contract, including pause/unpause and timelock configuration changes. Because
the action ID is deterministic for a given action payload, clients can compute
it locally from the same payload they pass to `propose_admin_action`, or look
it up from the proposal returned by the getter.

### Lifecycle

1. **Propose** — an authorized signer calls `propose_admin_action` with the
action payload. The contract stores the proposal as pending, records the
proposer as the first approval, and emits a proposal event containing the
action ID.
2. **Approve** — other authorized signers call `approve_admin_action` with the
action ID. Each signer may approve a given action only once; duplicate
approvals from the same address are rejected. Approvals are counted against
the configured multisig quorum threshold.
3. **Execute** — once the number of distinct authorized signer approvals
reaches the quorum threshold, the action becomes executable. Execution
applies the action and marks the proposal as executed so it cannot be
replayed.

A proposal below quorum remains pending and has no effect on contract state.

### Checking pending vs. executed

`get_pending_admin_action` returns the pending proposal for an action ID (or
`None` once it has been executed or does not exist). Clients can therefore
determine status by:

- calling `get_pending_admin_action(action_id)` — a returned proposal means the
action is still pending and awaiting approvals; `None` means it is either
executed or was never proposed;
- inspecting the emitted events — proposal, approval, and execution events
carry the action ID, allowing indexers to reconstruct the full lifecycle and
distinguish an executed action from one that was never proposed.

To verify execution specifically, clients should track the execution event for
the action ID (or confirm the resulting state change) rather than relying on
the absence of a pending proposal alone.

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
- #63: Incomplete Sta

/* … truncated 861 chars — edit only what you need near the top … */
