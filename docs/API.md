# Contract API Reference

Full reference for all public entry points in the SplitVault Soroban contract (`contracts/split/src/lib.rs`).

## Table of Contents

- [Initialization](#initialization)
- [Admin Management](#admin-management)
- [Pause & Circuit Breaker](#pause--circuit-breaker)
- [Invoice Lifecycle](#invoice-lifecycle)
- [Payment](#payment)
- [Release & Refund](#release--refund)
- [Invoice Controls](#invoice-controls)
- [Groups & Treasury](#groups--treasury)
- [Channels](#channels)
- [Disputes](#disputes)
- [Auctions](#auctions)
- [Templates & Cloning](#templates--cloning)
- [Subscriptions](#subscriptions)
- [Confidential Payments](#confidential-payments)
- [Timelock](#timelock)
- [Fee Management](#fee-management)
- [Analytics](#analytics)
- [Read Functions](#read-functions)

---

## Initialization

### `initialize`

```rust
pub fn initialize(
    env: Env,
    admin: Address,
    usdc_token: Address,
    treasury: Address,
    platform_fee_bps: u32,
    creation_fee: i128,
)
```

One-time setup. Sets the contract admin, USDC token address, treasury, platform fee basis points, and creation fee. Panics if called more than once.

---

## Admin Management

### `add_admin`

```rust
pub fn add_admin(env: Env, admin: Address, new_admin: Address, role: AdminRole)
```

Grants `new_admin` the specified role (`SuperAdmin` or `Operator`). Requires `admin` auth.

### `remove_admin`

```rust
pub fn remove_admin(env: Env, admin: Address, target: Address)
```

Revokes all admin roles from `target`. Requires `admin` auth.

### `propose_admin`

```rust
pub fn propose_admin(env: Env, admin: Address, new_admin: Address)
```

Two-step admin transfer: proposes `new_admin` as the pending admin.

### `accept_admin`

```rust
pub fn accept_admin(env: Env)
```

Completes the two-step admin transfer. Must be called by the pending admin.

### `whitelist_creator`

```rust
pub fn whitelist_creator(env: Env, admin: Address, address: Address)
```

Adds `address` to the creator whitelist. When the whitelist is non-empty, only whitelisted addresses can call `create_invoice`.

### `remove_creator`

```rust
pub fn remove_creator(env: Env, admin: Address, address: Address)
```

Removes `address` from the creator whitelist.

---

## Pause & Circuit Breaker

### `pause`

```rust
pub fn pause(env: Env, admin: Address)
```

Pauses the contract. All state-mutating operations are blocked except for addresses with a pause exemption.

**Which signer can pause (Issue #273):** the `admin` argument must satisfy one of two
paths, chosen by deployment state:

| Deployment state | Required signer | Behavior |
|---|---|---|
| Initialized (`initialize` has run, so a primary admin is stored) | The stored primary-admin address — i.e. the exact address passed to `initialize` | Any other signer, including one holding an `Operator` role, is rejected with `NotAuthorized`. Clients operating an initialized contract must pass the stored primary admin as `admin`, not an operator. |
| Uninitialized (no primary admin stored) | A signer holding an `Operator` role (or higher) in the RBAC map | `admin` is checked against the admin-role map. |

`admin.require_auth()` is always invoked, so the invocation must be signed by the
supplied `admin`. Emits the `contract_paused` (`ct_paused`) event.

### `unpause`

```rust
pub fn unpause(env: Env, admin: Address)
```

Resumes normal contract operation.

**Which signer can unpause (Issue #273):** authorization mirrors `pause` exactly.
On an initialized deployment only the stored primary-admin address (the one passed
to `initialize`) may unpause — pass it as `admin`; an `Operator` is rejected with
`NotAuthorized`. On an uninitialized deployment an `Operator` role (or higher)
suffices. `admin.require_auth()` is always invoked. Emits the `contract_unpaused`
(`ct_unpsd`) event.

### `is_paused`

```rust
pub fn is_paused(env: Env) -> bool
```

Returns whether the contract is currently paused.

### `pause_function`

```rust
pub fn pause_function(env: Env, admin: Address, function: Symbol)
```

Pauses a single named function while leaving others active.

### `unpause_function`

```rust
pub fn unpause_function(env: Env, admin: Address, function: Symbol)
```

Re-enables a previously paused function.

### `set_pause_exempt`

```rust
pub fn set_pause_exempt(env: Env, admin: Address, address: Address, exempt: bool)
```

Grants or revokes pause exemption for `address`. Exempt addresses can still call `create_invoice` while the contract is paused (but not while the circuit breaker is active).

### `activate_circuit_breaker`

```rust
pub fn activate_circuit_breaker(env: Env, admin: Address, reason: String)
```

Activates the emergency circuit breaker. Blocks **all** state-mutating operations including invoice creation — no exemptions apply. Emits `circuit_breaker_activated`.

### `deactivate_circuit_breaker`

```rust
pub fn deactivate_circuit_breaker(env: Env, admin: Address)
```

Deactivates the circuit breaker and returns the contract to normal operation. Emits `circuit_breaker_deactivated`.

### `get_circuit_breaker_status`

```rust
pub fn get_circuit_breaker_status(env: Env) -> CircuitBreakerStatus
```

Returns current circuit breaker state: `{ active: bool, reason: Option<String> }`.

---

## Invoice Lifecycle

### `create_invoice`

```rust
pub fn create_invoice(
    env: Env,
    creator: Address,
    recipients: Vec<Address>,
    amounts: Vec<i128>,
    token: Address,
    deadline: u64,
    options: InvoiceOptions,
) -> u64
```

Creates a new invoice. Returns the auto-incremented invoice ID.

**Parameters:**

| Name | Type | Description |
|------|------|-------------|
| `creator` | `Address` | Invoice creator; must sign the transaction |
| `recipients` | `Vec<Address>` | Ordered list of recipient addresses |
| `amounts` | `Vec<i128>` | Amount owed to each recipient in token units; `amounts[i]` → `recipients[i]` |
| `token` | `Address` | SAC token contract address (typically USDC) |
| `deadline` | `u64` | Unix timestamp after which the invoice can be refunded if unfunded |
| `options` | `InvoiceOptions` | Extended options struct (see below) |

**`InvoiceOptions` fields:**

| Field | Type | Description |
|-------|------|-------------|
| `co_creators` | `Vec<Address>` | Additional creators who share admin rights on the invoice |
| `allow_early_withdrawal` | `bool` | Allow creator to release before fully funded |
| `bonus_pool` | `i128` | Extra bonus amount distributed to early payers |
| `bonus_max_payers` | `u32` | Max payers eligible for the bonus |
| `creator_cosigner` | `Option<Address>` | Required co-author for creator actions |
| `velocity_limit` | `i128` | Max token units a single payer can send per `velocity_window` |
| `velocity_window` | `u64` | Window length in seconds for per-payer velocity limiting |
| `prerequisite_id` | `Option<u64>` | Block release until the referenced invoice is Released |
| `tranches` | `Vec<Tranche>` | Graduated release schedule (`timestamp`, `basis_points`) |
| `co_signers` | `Vec<Address>` | Addresses whose approval is required before release |
| `required_signatures` | `u32` | Number of co-signer approvals required (≤ `co_signers.len()`) |
| `penalty_bps` | `Option<u32>` | Late-payment penalty in basis points |
| `penalty_deadline` | `Option<u64>` | Soft deadline; payments after this incur `penalty_bps` |
| `min_funding_bps` | `Option<u32>` | Minimum funding threshold (e.g. 5000 = 50%) to allow release |
| `release_stages` | `Vec<u32>` | Creator-triggered staged release; each entry is basis points, must sum to 10 000 |
| `price_oracle` | `Option<Address>` | Oracle contract for dynamic pricing |
| `swap_tokens` | `Vec<Option<Address>>` | Per-recipient preferred output token for DEX swap on release |
| `tax_bps` | `Option<u32>` | Tax deduction in basis points, routed to `tax_authority` |
| `tax_authority` | `Option<Address>` | Recipient of the tax deduction |
| `insurance_premium_bps` | `Option<u32>` | Insurance premium in basis points |
| `smart_route` | `Option<bool>` | Enable smart routing for token swaps on release |
| `notification_contract` | `Option<Address>` | External contract called on status change |
| `overflow_behavior` | `OverflowBehavior` | What to do with overpayment: `Reject`, `Refund`, or `Donate` |
| `convert_to_stream` | `bool` | Register funds with the stream contract on release instead of direct transfer |
| `accepted_tokens` | `Vec<Address>` | Additional tokens accepted in `pay_with_token` |
| `forward_to` | `Option<Address>` | Auto-forward leftover funds to this address |
| `forward_invoice_id` | `Option<u64>` | Auto-forward leftover funds to another invoice |
| `split_rules` | `Vec<SplitRule>` | Per-recipient split rules (`Fixed`, `Percentage`, `Tiered`) evaluated at release |
| `auto_resolve_rules` | `Vec<ResolveRule>` | Pre-agreed auto-resolution rules evaluated when `auto_resolve` is called |
| `oracle_address` | `Option<Address>` | Oracle that must confirm a condition before release |
| `cross_chain_ref` | `Option<String>` | Cross-chain reference identifier |
| `allowed_payers` | `Option<Vec<Address>>` | Restrict payments to this allowlist; `None` = open |
| `payment_cooldown_secs` | `Option<u64>` | Per-payer cooldown window in seconds |
| `max_payments_per_window` | `Option<u32>` | Max payments per payer per window |
| `payment_window_secs` | `Option<u64>` | Window duration for payment rate limiting |
| `priorities` | `Vec<u32>` | Per-recipient release priority ordering |
| `refund_grace_secs` | `Option<u64>` | Grace period in seconds after deadline before refund is allowed |
| `scheduled_release_at` | `Option<u64>` | Scheduled release Unix timestamp |
| `require_kyc` | `bool` | Require payers to pass KYC before paying |

### `create_batch`

```rust
pub fn create_batch(
    env: Env,
    creator: Address,
    params: Vec<CreateInvoiceParams>,
) -> Vec<u64>
```

Creates multiple invoices atomically. Returns a vector of invoice IDs. All invoices use the same creator.

### `create_invoices_batch`

```rust
pub fn create_invoices_batch(
    env: Env,
    creator: Address,
    params: Vec<CreateInvoiceParams>,
    options: InvoiceOptions,
) -> Vec<u64>
```

Batch creation with shared `InvoiceOptions` applied to all invoices.

### `create_subscription`

```rust
pub fn create_subscription(
    env: Env,
    creator: Address,
    recipients: Vec<Address>,
    amounts: Vec<i128>,
    tokens: Vec<Address>,
) -> u64
```

Creates a recurring subscription invoice. Returns the invoice ID.

### `clone_invoice`

```rust
pub fn clone_invoice(
    env: Env,
    creator: Address,
    source_id: u64,
    overrides: CloneOverrides,
) -> u64
```

Creates a new invoice as a clone of `source_id`, optionally overriding deadline, amounts, recipients, or overflow behavior. Tracks lineage via `parent_invoice_id`. Emits `invoice_cloned`.

### `migrate_invoice`

```rust
pub fn migrate_invoice(env: Env, admin: Address, invoice_id: u64)
```

Admin-only: migrates a legacy invoice format to the current schema.

---

## Payment

### `pay`

```rust
pub fn pay(
    env: Env,
    payer: Address,
    invoice_id: u64,
    amount: i128,
    nonce: u64,
    _auto_convert: bool,
    donate_on_failure: bool,
)
```

Core payment entry point. Transfers `amount` of the invoice token from `payer` to the contract. Auto-releases if fully funded and no guards are active. `nonce` prevents replay. Emits `payment_received`.

### `pay_with_attestation`

```rust
pub fn pay_with_attestation(
    env: Env,
    payer: Address,
    invoice_id: u64,
    amount: i128,
    nonce: u64,
    attestation_hash: BytesN<32>,
    signature: BytesN<64>,
    signer_pubkey: BytesN<32>,
    _auto_convert: bool,
)
```

Payment with an off-chain attestation (e.g. proof of work completion). The attestation is recorded on-chain.

### `pay_with_token`

```rust
pub fn pay_with_token(
    env: Env,
    payer: Address,
    invoice_id: u64,
    amount: i128,
    token: Address,
    nonce: u64,
)
```

Pay using an alternative token listed in `accepted_tokens`. The contract swaps to the invoice base token via the configured DEX.

### `pay_with_memo`

```rust
pub fn pay_with_memo(
    env: Env,
    payer: Address,
    memo: u64,
    amount: i128,
    nonce: u64,
    _auto_convert: bool,
    via: Option<Address>,
)
```

Pay by memo ID rather than explicit invoice ID. Useful for payment-link flows.

### `bridge_pay`

```rust
pub fn bridge_pay(
    env: Env,
    payer: Address,
    invoice_id: u64,
    amount: i128,
    source_chain: String,
    bridge_ref: String,
)
```

Records a cross-chain bridge payment. The bridge relayer calls this after funds arrive on Stellar.

### `pool_pay`

```rust
pub fn pool_pay(env: Env, payer: Address, payments: Vec<InvoicePayment>)
```

Batched payment across multiple invoices in a single transaction. Each `InvoicePayment` is `{ invoice_id: u64, amount: i128 }`.

### `commit_payment`

```rust
pub fn commit_payment(env: Env, payer: Address, invoice_id: u64, commitment_hash: BytesN<32>)
```

First step of the two-transaction commit-reveal payment flow (front-running protection for standard payments). Requires `payer` authorization and checks that `pay` is not paused.

- **Lifecycle**: Records `PaymentCommitment { commitment_hash, commit_ledger }` in persistent storage keyed by `(invoice_id, payer)` and extends its TTL past the expiry window. Rejects with `ActiveCommitmentExists` if an unrevealed commitment already exists for `(invoice_id, payer)`. Emits `payment_committed(invoice_id, payer, commit_ledger)`.
- **No funds move on commit**: Token transfer and invoice accounting happen only when `reveal_payment` succeeds.
- **Difference from confidential payments**: Unlike `pay_confidential` (which records an opaque commitment and range proof, emits `payment_received` with amount `0`, and settles via `reveal_confidential_total`) or Pedersen confidential payments (`pay` + `reveal_confidential_payment`, which hash a serialized BLS12-381 G1 curve point `C = value*G + blinding*H`), `commit_payment` commits to a plain SHA-256 digest of XDR-encoded `(invoice_id, amount)` plus a raw 32-byte `salt`.

#### Canonical Commitment Hash Encoding

The contract computes `commitment_hash` as `sha256(preimage)` over a 64-byte concatenation:

1. `invoice_id.to_xdr()` — 12 bytes (`ScVal::U64`: 4-byte discriminant `0x00000004` + 8-byte big-endian `u64`)
2. `amount.to_xdr()` — 20 bytes (`ScVal::I128`: 4-byte discriminant `0x0000000a` + 8-byte big-endian `hi: i64` + 8-byte big-endian `lo: u64`)
3. `salt` — 32 raw bytes (`BytesN<32>`, appended directly without an XDR wrapper)

**Example** (`invoice_id = 1`, `amount = 500`, `salt = 0x1111...11` [32 bytes of `0x11`]):

- `invoice_id.to_xdr()`: `000000040000000000000001` (12 bytes)
- `amount.to_xdr()`: `0000000a000000000000000000000000000001f4` (20 bytes)
- `salt`: `1111111111111111111111111111111111111111111111111111111111111111` (32 bytes)
- `SHA-256(preimage)`: `7c46e604ee914ae9da3c060cd3a03000f5e33db588a350c87b431dc8fc1aa513`

### `reveal_payment`

```rust
pub fn reveal_payment(
    env: Env,
    payer: Address,
    invoice_id: u64,
    amount: i128,
    salt: BytesN<32>,
    nonce: u64,
    auto_convert: bool,
    donate_on_failure: bool,
)
```

Second step of the commit-reveal payment flow. Requires `payer` authorization and checks that `pay` is not paused.

- **Validation**: Loads the stored commitment for `(invoice_id, payer)` (panics `"commitment not found"` if absent), verifies `current_ledger - commit_ledger <= get_commitment_expiry()` (panics `"CommitmentExpired"` if expired), and checks that `sha256(invoice_id.to_xdr() || amount.to_xdr() || salt)` equals the stored `commitment_hash` (panics `"CommitmentMismatch"` on mismatch).
- **Resulting payment semantics**: Removes the commitment from persistent storage and executes the standard `_pay` flow—transferring `amount` from `payer`, updating `funded`, recording the payment, auto-releasing if the funding target is met, and honoring `auto_convert` and `donate_on_failure`.

### `get_commitment_expiry`

```rust
pub fn get_commitment_expiry(env: Env) -> u32
```

Returns the configured commitment expiry window in ledgers (defaults to `100` ledgers when `set_commitment_expiry` has not been called).

### `pay_confidential`

```rust
pub fn pay_confidential(
    env: Env,
    payer: Address,
    invoice_id: u64,
    commitment: BytesN<32>,
    range_proof: Bytes,
)
```

Confidential payment where the amount is hidden. Stores a Pedersen commitment and range proof on-chain. The actual amount is revealed later via `reveal_confidential_total`. Emits `payment_received` with amount 0.

### `reveal_confidential_total`

```rust
pub fn reveal_confidential_total(
    env: Env,
    invoice_id: u64,
    decrypted_sum: i128,
    range_proof: BytesN<32>,
)
```

Reveals the total funded amount for a confidential invoice. Once revealed, normal release logic applies.

### `get_confidential_payment_count`

```rust
pub fn get_confidential_payment_count(env: Env, invoice_id: u64) -> u32
```

Returns the number of confidential payment commitments recorded for an invoice.

### `compress_payments`

```rust
pub fn compress_payments(env: Env, invoice_id: u64)
```

Aggregates all payment shards into a single compact record to save storage rent.

---

## Release & Refund

### `release`

```rust
pub fn release(env: Env, invoice_id: u64)
```

Routes funds to all recipients. Can be called by anyone once the invoice is fully funded and all guards are cleared (co-signers, prerequisite, tranches, oracle condition, min funding, scheduled release). Emits `invoice_released`.

### `release_to_recipient`

```rust
pub fn release_to_recipient(env: Env, invoice_id: u64, recipient: Address)
```

Releases the pending payout to a single recipient. Used when the invoice has per-recipient pending payouts.

### `claim`

```rust
pub fn claim(env: Env, invoice_id: u64, recipient: Address)
```

Pull-payment claim for an individual recipient on a released invoice.

- **Caller & Auth**: Must be authorized by `recipient` (`recipient.require_auth()`), and the contract must not be paused.
- **Eligibility**:
  - `invoice.status` must be `InvoiceStatus::Released` (otherwise panics `"invoice not released"`).
  - `recipient` must be present in `invoice.recipients` (otherwise panics `"recipient not in invoice"`).
  - `invoice.claimed` at `recipient`'s index must be `0` (otherwise panics `"recipient already claimed"`).
- **Applicable Route & Payout**: Computes the recipient's proportional share of `invoice.funded` (using `ratios` / `ratio_denominator` when configured, or `amounts[idx] / total` with the last recipient receiving the remainder), deducts any applicable platform fee (waived for addresses in the platform fee waiver list) and `tax_bps` (transferred to `tax_authority`), and sends `payout = proportional - fee - tax` in `invoice.tokens[idx]` (base token units). Routes through `execute_smart_route` if `smart_route` is enabled, or transfers directly to `recipient` otherwise.
- **Audit & Read Endpoint**: Appends an audit log entry with action `"claim"` for `recipient`. Query [`get_recipient_claimed`](#get_recipient_claimed) to inspect a recipient's recorded claimed amount. Note that in the current contract implementation, `claim` saves the invoice without incrementing `invoice.claimed[idx]` (unlike `drip_claim`), so `get_recipient_claimed` continues to return `0` after `claim` unless `invoice.claimed` was updated via `drip_claim`.

### `trigger_scheduled_release`

```rust
pub fn trigger_scheduled_release(env: Env, invoice_id: u64)
```

Triggers release for an invoice that has a `scheduled_release_at` timestamp that has passed.

### `sign_release`

```rust
pub fn sign_release(env: Env, invoice_id: u64, signer: Address)
```

Records a co-signer approval. Once `required_signatures` approvals are collected, `release` becomes callable. Emits `invoice_partially_released` when threshold is reached.

### `refund`

```rust
pub fn refund(env: Env, invoice_id: u64)
```

Refunds all payers proportionally. Can be called by anyone after `deadline` passes if the invoice is not fully funded (and `refund_grace_secs` has elapsed if set). Emits `invoice_refunded` and per-payer `payer_refunded`.

The payer vector processed per call is bounded by `MAX_REFUND_BATCH` (see
`contracts/invoice-escrow/src/lib.rs`). A batch at or below the cap succeeds; a
larger batch is rejected before any transfer or storage work is performed.
Consecutive capped batches are supported, so a refund with more payers than the
cap is completed by calling `refund` repeatedly until all payers are settled.
=======

### `simulate_release`

```rust
pub fn simulate_release(env: Env, invoice_id: u64) -> SimulateReleaseResult
```

Estimates the compute cost of releasing an invoice. Returns `{ cpu_instructions: u64, stroops_estimate: i128 }`. Does not mutate state.

### `lock_recipient_share`

```rust
pub fn lock_recipient_share(
    env: Env,
    invoice_id: u64,
    recipient: Address,
) -> Result<(), ContractError>
```

Locks a single recipient's share for `invoice_id`.

- **Authorization:** Admin-only (`require_admin`, requiring the stored primary `admin` signer via `admin.require_auth()`).
- **Validation:** Verifies `recipient` is listed in `invoice.recipients`, returning `Err(ContractError::RecipientNotFound)` (code `62`) otherwise. Traps with `InvoiceNotFound` if `invoice_id` does not exist.
- **Behavior during release:** When `release` runs, locked recipients are skipped for token transfer and their computed proportional share is accumulated in persistent `UnreleasedFunds` (`unreleased_funds_key`), while unlocked recipients receive their normal payouts.
- **Event (administrative transition):** Emits `recipient_share_locked` with topics `("split", "sh_lock", invoice_id)` and data `(recipient, admin)`.

### `unlock_recipient_share`

```rust
pub fn unlock_recipient_share(
    env: Env,
    invoice_id: u64,
    recipient: Address,
) -> Result<(), ContractError>
```

Clears the administrative lock flag on `recipient`'s share for `invoice_id`.

- **Authorization:** Admin-only (`require_admin`). Returns `Err(ContractError::RecipientNotFound)` (code `62`) if `recipient` is not in `invoice.recipients`.
- **Does not settle funds:** Clearing the lock is purely an administrative state transition; it **does not** transfer any tokens or release accumulated `UnreleasedFunds`. To distribute previously held funds, the operator must also call `release_locked_funds` and then `release`.
- **Event (administrative transition):** Emits `recipient_share_unlocked` with topics `("split", "sh_unlk", invoice_id)` and data `(recipient, admin)`.

### `release_locked_funds`

```rust
pub fn release_locked_funds(env: Env, invoice_id: u64) -> Result<(), ContractError>
```

Stages accumulated `UnreleasedFunds` for distribution after locked recipient shares have been unlocked.

- **Authorization:** Admin-only (`require_admin`).
- **Separate release step:** Reads the `UnreleasedFunds` accumulator for `invoice_id`. If `<= 0`, returns `Ok(())` as a no-op. Otherwise, resets the accumulator to `0` and adds the accumulated amount back into `invoice.funded`. **This call does not transfer tokens directly and emits no event**; the caller must follow up with `release` (while the invoice is in `Pending` or `PartiallyReleased` status and all release guards are satisfied) to actually transfer funds to the now-unlocked recipients.
- **Events (administrative transition vs. transfer completion):**

| Step | Entry point | Emits | Meaning |
|---|---|---|---|
| Lock share | `lock_recipient_share` | `("split", "sh_lock", invoice_id)` -> `(recipient, admin)` | Administrative lock set |
| Unlock share | `unlock_recipient_share` | `("split", "sh_unlk", invoice_id)` -> `(recipient, admin)` | Administrative lock cleared (no transfer) |
| Stage withheld funds | `release_locked_funds` | *(none)* | Moves `UnreleasedFunds` back into `invoice.funded` |
| Settle transfers | `release` | `("pyt_init", invoice_id, recipient_index)` -> `(recipient, amount)` per paid recipient; `("split", "released", invoice_id)` -> `(recipients, event_seq)` | Actual token transfer completion |

### `claim_fallback`

```rust
pub fn claim_fallback(env: Env, recipient: Address, invoice_id: u64)
```

Claims a recipient's held fallback / failed-payout balance for `invoice_id` after normal routing or transfer fails during release.

- **Claimant identity & authorization:** Enforces `recipient.require_auth()`. Only the `recipient` address itself may claim its balance. (Note parameter order: `claim_fallback(recipient, invoice_id)` vs. `get_fallback_balance(invoice_id, recipient)`.)
- **Balance units:** Transfers `amount` (`i128`) in the invoice's **funding token's** smallest unit (`invoice.funding_token`).
- **When claimable:** Callable whenever `amount > 0` for `(invoice_id, recipient)` in either unified failed-payout storage (`failed_payout_record_key`, populated when payout routing/transfer fails during release) or legacy fallback escrow storage (`fallback_escrow_key`). Traps with `"no payout balance to claim"` if no positive balance is present.
- **How to confirm settlement:** `claim_fallback` clears the stored balance (removing `failed_payout_record_key`, removing `recipient` from `failed_payouts_key`, and removing `fallback_escrow_key` if present) before transferring tokens to `recipient`. After settlement:
  1. `recipient`'s funding-token balance increases by `amount` (and the funding token emits a `transfer` event).
  2. `get_fallback_balance(invoice_id, recipient)` returns `0` (and `get_failed_payouts(invoice_id)` no longer lists `recipient`).
  3. Any repeat call to `claim_fallback(recipient, invoice_id)` traps with `"no payout balance to claim"`.

---

## Invoice Controls

### `approve_invoice`

```rust
pub fn approve_invoice(env: Env, invoice_id: u64)
```

Approver confirms the invoice. Required before release when an approver is set.

### `pause_invoice`

```rust
pub fn pause_invoice(
    env: Env,
    creator: Address,
    invoice_id: u64,
    reason: Option<String>,
    auto_resume_at: Option<u64>,
)
```

Creator pauses a specific invoice, blocking payments and release. Optionally sets an `auto_resume_at` timestamp. Emits `invoice_paused`.

### `resume_invoice`

```rust
pub fn resume_invoice(env: Env, creator: Address, invoice_id: u64)
```

Creator resumes a paused invoice. Emits `invoice_resumed`.

### `admin_freeze`

```rust
pub fn admin_freeze(env: Env, admin: Address, invoice_id: u64, reason: String)
```

Admin-level freeze that overrides creator controls. Emits `invoice_admin_frozen`.

### `admin_unfreeze`

```rust
pub fn admin_unfreeze(env: Env, admin: Address, invoice_id: u64)
```

Lifts an admin freeze. Emits `invoice_admin_unfrozen`.

### `admin_force_resume`

```rust
pub fn admin_force_resume(env: Env, admin: Address, invoice_id: u64)
```

Admin override to resume an invoice paused by the creator.

### `confirm_condition`

```rust
pub fn confirm_condition(env: Env, invoice_id: u64)
```

Called by the configured `oracle_address` to confirm the off-chain condition is met, unblocking release.

### `add_allowed_payer`

```rust
pub fn add_allowed_payer(env: Env, creator: Address, invoice_id: u64, payer: Address)
```

Adds `payer` to the invoice's allowed payer list. Only the creator can call this.

### `remove_allowed_payer`

```rust
pub fn remove_allowed_payer(env: Env, creator: Address, invoice_id: u64, payer: Address)
```

Removes `payer` from the allowed payer list.

### `update_metadata_hash`

```rust
pub fn update_metadata_hash(env: Env, invoice_id: u64, creator: Address, new_hash: BytesN<32>)
```

Updates the off-chain metadata hash (IPFS CID or SHA-256) associated with the invoice.

### `set_reminder`

```rust
pub fn set_reminder(env: Env, who: Address, invoice_id: u64, remind_at: u64)
```

Schedules a reminder event for `who` at `remind_at` timestamp.

### `cancel_reminder`

```rust
pub fn cancel_reminder(env: Env, who: Address, invoice_id: u64)
```

Cancels a reminder previously scheduled by `who` for `invoice_id`. Requires `who` auth. Cancellation is scoped to the caller: only the owner's own reminder is removed, so other accounts' reminders for the same invoice remain scheduled and can still fire. A cancelled reminder cannot be triggered — `trigger_reminder` is a no-op (no event) for a cancelled reminder. Emits `reminder_cancelled`.

### `trigger_reminder`

```rust
pub fn trigger_reminder(env: Env, invoice_id: u64, who: Address)
```

Fires the reminder event if `remind_at` has passed. Emits `payment_reminder`. Does nothing if the reminder was cancelled via `cancel_reminder`.

---

## Groups & Treasury

### `group_treasury_create`

```rust
pub fn group_treasury_create(
    env: Env,
    creator: Address,
    invoice_ids: Vec<u64>,
    treasury: Address,
) -> u64
```

Groups a set of invoices under a shared treasury. Returns a group ID. All invoices must release before the treasury distributes funds.

---

## Channels

### `open_channel`

```rust
pub fn open_channel(env: Env, payer: Address, invoice_id: u64, deposit: i128)
```

Opens a payment channel for streaming micro-payments toward an invoice.

### `channel_pay`

```rust
pub fn channel_pay(env: Env, payer: Address, invoice_id: u64, amount: i128)
```

Sends a micro-payment through an open channel.

### `close_channel`

```rust
pub fn close_channel(env: Env, payer: Address, invoice_id: u64)
```

Closes the channel and settles the final balance.

---

## Disputes

### `set_arbiter`

```rust
pub fn set_arbiter(env: Env, admin: Address, invoice_id: u64, arbiter: Address)
```

Assigns an arbiter to an invoice. Only admins can set arbiters.

### `raise_dispute`

```rust
pub fn raise_dispute(env: Env, invoice_id: u64, arbiter: Address)
```

Raises a dispute for an invoice. Blocks release until the arbiter resolves it.

### `resolve_dispute`

```rust
pub fn resolve_dispute(env: Env, invoice_id: u64, arbiter: Address, resolution: ResolveAction)
```

Arbiter resolves the dispute with either `ResolveAction::Release` or `ResolveAction::Refund`.

---

## Templates & Cloning

### `set_template`

```rust
pub fn set_template(
    env: Env,
    creator: Address,
    name: Symbol,
    recipients: Vec<Address>,
    amounts: Vec<i128>,
    token: Address,
)
```

Saves a reusable invoice template under `(creator, name)`.

### `get_template`

```rust
pub fn get_template(env: Env, creator: Address, name: Symbol) -> InvoiceTemplate
```

Returns the template for `(creator, name)`.

---

## Subscriptions

### `create_subscription`

```rust
pub fn create_subscription(
    env: Env,
    creator: Address,
    recipients: Vec<Address>,
    amounts: Vec<i128>,
    tokens: Vec<Address>,
) -> u64
```

Creates a subscription invoice. The subscription params are stored and can be used to spawn recurring invoices.

---

## Confidential Payments

See the [Payment](#payment) section for `pay_confidential`, `reveal_confidential_total`, and `get_confidential_payment_count`.

See [`docs/ISSUE_295_CONFIDENTIAL_PAYMENTS.md`](./ISSUE_295_CONFIDENTIAL_PAYMENTS.md) for full design notes.

---

## Timelock

### `set_timelock_secs`

```rust
pub fn set_timelock_secs(env: Env, admin: Address, secs: u64)
```

Sets the global timelock delay in seconds. Admin actions queued via `queue_action` must wait this long before execution.

### `queue_action`

```rust
pub fn queue_action(env: Env, admin: Address, action: TimelockAction) -> u64
```

Queues a timelocked admin action. Returns an `action_id`. Emits `action_queued`.

### `execute_action`

```rust
pub fn execute_action(env: Env, action_id: u64)
```

Executes a queued action once the timelock has elapsed. Emits `action_executed`.

### `cancel_action`

```rust
pub fn cancel_action(env: Env, admin: Address, action_id: u64)
```

Cancels a pending timelocked action. Emits `action_cancelled`.

### `get_queued_action`

```rust
pub fn get_queued_action(env: Env, action_id: u64) -> Option<QueuedAction>
```

Returns the stored record for `action_id`, allowing clients to reconcile state
without replaying events. Results:

| Result | Meaning |
|--------|---------|
| `Some(action)` with `executed == false` | Pending — queued and not yet executed or cancelled |
| `Some(action)` with `executed == true` | Executed — the action has already run |
| `None` | Absent — the ID was never queued, or it was cancelled |

Cancelled IDs are removed from storage, so a cancelled action is indistinguishable
from an ID that was never queued: both return `None`. Clients that need to
distinguish cancellation from absence should track `action_cancelled` events.

---

## Fee Management

### `set_creation_fee`

```rust
pub fn set_creation_fee(env: Env, admin: Address, creation_fee: i128)
```

Sets the flat fee charged per `create_invoice` call, deducted from the creator and sent to treasury.

### `get_creation_fee`

```rust
pub fn get_creation_fee(env: Env) -> i128
```

Returns the current creation fee.

### `set_fee_tiers`

```rust
pub fn set_fee_tiers(env: Env, admin: Address, tiers: Vec<FeeTier>)
```

Sets volume-based platform fee tiers. Each `FeeTier` has `{ volume_threshold: u64, fee_bps: u32 }`. Tiers must be sorted by threshold ascending. Max 5 tiers.

### `get_fee_tiers`

```rust
pub fn get_fee_tiers(env: Env) -> Vec<FeeTier>
```

Returns all configured fee tiers.

### `get_applicable_fee`

```rust
pub fn get_applicable_fee(env: Env, creator: Address) -> u32
```

Returns the effective fee basis points for `creator` based on their lifetime volume and the configured tiers.

### `get_platform_fee_bps`

```rust
pub fn get_platform_fee_bps(env: Env) -> u32
```

Returns the global platform fee in basis points.

### `add_platform_fee_waiver`

```rust
pub fn add_platform_fee_waiver(env: Env, admin: Address, address: Address)
```

Adds `address` to the platform fee waiver list. Waived addresses pay 0% platform fee at release.

### `remove_platform_fee_waiver`

```rust
pub fn remove_platform_fee_waiver(env: Env, admin: Address, address: Address)
```

Removes `address` from the fee waiver list.

### `is_platform_fee_waived`

```rust
pub fn is_platform_fee_waived(env: Env, address: Address) -> bool
```

Returns whether `address` is on the fee waiver list.

### `set_creator_volume_cap`

```rust
pub fn set_creator_volume_cap(env: Env, admin: Address, creator: Address, cap: i128)
```

Sets a per-creator lifetime volume cap. Creation is blocked once the cap is reached.

---

## Analytics

### `get_creator_stats`

```rust
pub fn get_creator_stats(env: Env, creator: Address) -> CreatorStats
```

Returns aggregated stats for a creator:

```rust
pub struct CreatorStats {
    pub total_invoices: u32,      // invoices created
    pub total_raised: u64,        // total amount raised across all invoices
    pub total_released: u64,      // total amount released to recipients
    pub total_payers: u32,        // unique payer count
    pub avg_funding_time_ledgers: u32, // running average funding time in ledgers
}
```

### `get_creator_volume_used`

```rust
pub fn get_creator_volume_used(env: Env, creator: Address) -> i128
```

Returns the creator's total lifetime invoice volume (used for fee tier qualification).

---

### Dashboard creator aggregates

`get_creator_dashboard(creator)` returns lifecycle counts and raw amount sums for
the creator across registered Split contracts. The counts are unitless and track
recorded creation, release, and refund events. Each volume adds an integer in
the unit supplied by Split for that lifecycle event. For a standard
single-token invoice, these are the token's smallest units. When
`pay_with_token` swaps an alternative payment asset, the payment is credited
in the invoice's funding token. Use the credited or settled amount for that
asset, with its decimals, when presenting the lifecycle.

For example, suppose a creator creates a 10 USDC invoice and a 2 XLM invoice,
both with seven decimal places. A payer settles the USDC invoice using an
alternative token that swaps into 10 USDC. Another payer funds 1 XLM of the
XLM invoice and receives a full refund of that payment.

| Dashboard field | Value | Client presentation |
|---|---:|---|
| `invoice_count` | 2 | 2 invoices created |
| `released_count` | 1 | 1 release |
| `refunded_count` | 1 | 1 refund |
| `total_volume` | 120,000,000 | Created volume of 10 USDC and 2 XLM |
| `released_volume` | 100,000,000 | 10 USDC released |
| `refunded_volume` | 10,000,000 | 1 XLM refunded |

The raw sum `120,000,000` has no common monetary unit. For mixed assets, use
invoice and lifecycle data to group amounts by token contract address and scale
each subtotal using that token's decimals. For invoices that settle in multiple
recipient assets, use the individual settlement amounts and their token
addresses to display payouts. The dashboard response alone cannot reconstruct
those asset subtotals. Clients can always display counts independently.

Split passes its contract address to each ingestion method, and the dashboard
requires both registration and authorization from that address. Upgrade the
Split caller and dashboard interface together. A configured Split whose
dashboard rejects ingestion will fail the enclosing lifecycle call atomically.
The dashboard admin can use `revoke_split_contract(address)` to remove a single
registration.

Reads and writes refresh an existing creator aggregate when its remaining
lifetime falls below half of the refresh target. The target is 240,000 ledgers
or the network maximum if lower. A lookup must be submitted on-chain for its
TTL update to persist. An absent creator returns zeroed metrics
without creating a storage entry. Archived persistent entries follow the
network's restoration process.

## Read Functions

### `get_invoice`

```rust
pub fn get_invoice(env: Env, invoice_id: u64) -> Invoice
```

Returns the full merged invoice view (hot fields + core + ext).

### `get_invoice_snapshot`

```rust
pub fn get_invoice_snapshot(env: Env, invoice_id: u64) -> InvoiceSnapshot
```

Returns a compact snapshot: `{ id, status, funded, total, creator, deadline }`.

### `get_invoice_ext3`

```rust
pub fn get_invoice_ext3(env: Env, invoice_id: u64) -> InvoiceExt3
```

Returns Wave 6 extended fields including `release_delay_ledgers`, `metadata_hash`, `payment_token`, and `target_usd_cents`.

### Hot invoice reads — `get_invoice_deadline`, `get_invoice_funded`, `get_invoice_status`

```rust
pub fn get_invoice_deadline(env: Env, invoice_id: u64) -> Option<u64>
pub fn get_invoice_funded(env: Env, invoice_id: u64) -> Option<i128>
pub fn get_invoice_status(env: Env, invoice_id: u64) -> Option<InvoiceStatus>
```

Compact reads of a single hot field, served from the instance hot-cache entry
(`InvoiceHot`) when present and falling back to the persisted/instance core
record otherwise. `get_invoice_status` is computed dynamically: a `Pending`
invoice whose deadline has passed is surfaced as `Expired` without an on-chain
`notify_expired` call.

#### Missing-invoice behavior (Issue #278)

The `Option<T>` return signatures are **not** used to represent absence. For an
unknown `invoice_id` these functions trap with `ContractError::InvoiceNotFound`
(error code `2`) instead of returning `None`. In practice the returned `Option`
is always `Some` for a present invoice, so a generated client that treats a `None`
result as "no such invoice" is mistaken — the call traps rather than returning
`None`.

Because absence surfaces as a trap, clients that need to distinguish "absent"
from "present" must use the generated `try_*` variant and match on the
`Err(InvoiceNotFound)` branch. The `try_*` variants convert the trap into a
`Result`, so absence becomes a recoverable `Err` instead of a failed invocation.

##### Rust client example (mirrors `test_get_invoice_*_not_found`)

```rust
// `try_get_invoice_funded` returns Result<Option<i128>, _>; the Err branch
// carries InvoiceNotFound (code 2) for an unknown invoice_id.
match c.try_get_invoice_funded(&invoice_id) {
    Ok(Ok(Some(funded))) => { /* present invoice */ }
    Ok(Ok(None)) => { /* unreachable for the on-chain trap path */ }
    Ok(Err(e)) => { /* host error decoding the result */ }
    Err(e) => {
        // Absence lands here. Match the numeric code for InvoiceNotFound (= 2).
        if e.code() == 2u32 {
            // no such invoice — handle absence
        } else {
            // other contract error
        }
    }
}
```

##### TypeScript client example

For a Soroban client generated from the contract ABI, the `try_` invocation
resolves with a `Result` whose `Err` carries the error code; treat code `2`
(`InvoiceNotFound`) as "absent":

```ts
const result = await client.try_get_invoice_funded({ invoice_id });
if (result.isErr()) {
  if (result.error.code === 2 /* InvoiceNotFound */) {
    // invoice does not exist — handle absence
  } else {
    // other contract error
  }
} else {
  const funded = result.value; // i128
}
```

##### Don't do this

Calling the non-`try` variant (`get_invoice_funded`, `get_invoice_deadline`,
`get_invoice_status`) on an unknown `invoice_id` traps with `InvoiceNotFound`
and reverts the enclosing transaction; absence is **not** signalled via `None`.

## Auctions

### `place_bid`

```rust
pub fn place_bid(env: Env, bidder: Address, invoice_id: u64, amount: i128)
```

Places a bid on an invoice auction. Accepted bids are appended to the invoice's bid list, bounded by the documented auction capacity (`MAX_AUCTION_BIDS`); bids beyond capacity are rejected. Each accepted bid emits exactly one structured bid event identifying the invoice and the bid amount. Rejected bids emit no event.

### `settle_auction`

```rust
pub fn settle_auction(env: Env, invoice_id: u64)
```

Settles a completed auction. Settlement iterates the accepted bids once, so its work is bounded by the auction capacity: an auction at `MAX_AUCTION_BIDS` settles within the supported resource budget and accounts for every accepted bid.

---

## Read Functions

### `get_audit_log`

```rust
pub fn get_audit_log(env: Env, id: u64) -> Vec<AuditEntry>
```

Returns the ordered list of `{ action, actor, timestamp }` entries for an invoice.

### `get_recipient_claimed`

```rust
pub fn get_recipient_claimed(env: Env, invoice_id: u64, recipient: Address) -> i128
```

Returns the recorded claimed amount for `recipient` on `invoice_id` in base token units (stroops / smallest unit of the recipient's token), or `0` if `recipient` has not claimed or is not in `invoice.recipients`.

- **Drip invoices (`drip_claim`)**: Returns the cumulative vested amount withdrawn by `recipient` so far.
- **Direct claims (`claim`)**: Returns `invoice.claimed[idx]` (currently `0` because `claim` does not mutate `invoice.claimed`).

### `get_renewed_invoice_id`

```rust
pub fn get_renewed_invoice_id(env: Env, invoice_id: u64) -> Option<u64>
```

Returns `Some(successor_id)` if `invoice_id` was manually renewed via `renew_invoice`, or `None` before renewal or for unrelated/non-existent invoice IDs. Preserves the `u64` invoice ID namespace and remains readable after normal source finalization.

### `get_deposit`

```rust
pub fn get_deposit(env: Env, invoice_id: u64, payer: Address) -> i128
```

Returns the recorded deposit for `payer` on `invoice_id`. The value is a
**historical contribution record**, not an outstanding balance, and its meaning
depends on the invoice lifecycle state:

| Invoice state | `get_deposit` result | Interpretation |
|---------------|----------------------|----------------|
| Active (unfunded / partially funded) | Amount contributed so far | Outstanding contribution; also the amount that would be refunded |
| Released | Amount contributed at release | Historical contribution only — funds have already been paid out to recipients |
| Refunded | `0` | The payer key is removed during `refund`, so no record remains |

Clients displaying history should treat a non-zero result on a released invoice
as a past contribution, not as a claimable balance. On refunded invoices the
absence of a record (zero) is expected and does not mean the payer never paid.

### `get_receipt_token`

```rust
pub fn get_receipt_token(env: Env, invoice_id: u64, payer: Address) -> Option<Address>
```

Returns the NFT receipt token address minted to `payer` for this invoice, if any.

### `get_usdc_token`

```rust
pub fn get_usdc_token(env: Env) -> Address
```

Returns the configured USDC token contract address.

### `get_treasury`

```rust
pub fn get_treasury(env: Env) -> Address
```

Returns the platform treasury address.

### `get_creator_volume_cap`

```rust
pub fn get_creator_volume_cap(env: Env, creator: Address) -> i128
```

Returns the volume cap set for `creator` (0 = no cap).

### `get_archive_after_ledgers`

```rust
pub fn get_archive_after_ledgers(env: Env) -> u64
```

Returns the number of ledgers after which released/refunded invoices are eligible for archival.

### `get_dashboard_contract`

```rust
pub fn get_dashboard_contract(env: Env) -> Option<Address>
```

Returns the linked dashboard contract address, if configured.

### `get_fallback_balance`

```rust
pub fn get_fallback_balance(env: Env, invoice_id: u64, recipient: Address) -> i128
```

Returns the legacy fallback escrow balance (`fallback_escrow_key`) held for `(invoice_id, recipient)` in the invoice's **funding token's** smallest unit (`0` if none). No authorization is required.

After normal routing fails during release, failed payouts are recorded in unified failed-payout storage (`failed_payouts_key` / `failed_payout_record_key`). [`claim_fallback`](#claim_fallback) checks both storages and settles whichever balance is positive; once claimed, `get_fallback_balance` returns `0` and repeat claims trap.

### `is_paused`

See [Pause & Circuit Breaker](#pause--circuit-breaker).

### `extend_deadline`

```rust
pub fn extend_deadline(env: Env, invoice_id: u64, new_deadline: u64, caller: Address)
```

Extends the deadline of a `Pending`, non-disputed invoice while the contract is unpaused.

- **Timestamp units:** `new_deadline` is in **Unix epoch seconds** (`u64`, compared against `env.ledger().timestamp()` and must be strictly greater than `invoice.deadline`).
- **State guards:** requires the contract not to be paused, `invoice.status == InvoiceStatus::Pending`, `!invoice.disputed`, and `new_deadline > invoice.deadline`.
- **Caller & cosigning requirements:**
  - `caller.require_auth()` is always enforced.
  - **When `invoice.creator_cosigner` is `Some(cosigner)`:** both `invoice.creator.require_auth()` and `cosigner.require_auth()` are required; neither co-creators nor delegates bypass cosigning.
  - **When `invoice.creator_cosigner` is `None`:** `caller` must be the invoice `creator`, one of its `co_creators`, or the invoice-scoped delegate assigned via `delegate_invoice(invoice_id, delegate)`.
- **Audit & events:** appends an `extend` audit entry for `caller` and emits the `deadline_extended` event.

### `delegate_invoice` / `revoke_delegate` / `get_delegate`

```rust
pub fn delegate_invoice(env: Env, invoice_id: u64, delegate: Address)
pub fn revoke_delegate(env: Env, invoice_id: u64)
pub fn get_delegate(env: Env, invoice_id: u64) -> Option<Address>
```

Assigns, revokes, or inspects an invoice-scoped delegate authorized to call management entry points such as `extend_deadline` when no `creator_cosigner` is configured. Delegation is strictly scoped to `invoice_id` and does not grant authority over other invoices owned by the same creator.

### `set_overfunding_policy` / `get_overfunding_policy`

```rust
pub fn set_overfunding_policy(env: Env, creator: Address, invoice_id: u64, policy: OverfundingPolicy)
pub fn get_overfunding_policy(env: Env, invoice_id: u64) -> OverfundingPolicy
```

Configures or inspects how payments exceeding the remaining invoice target are handled:

| Variant | Behavior on excess payment |
|---|---|
| `OverfundingPolicy::Cap` *(default)* | Preserves legacy behavior by delegating to the invoice's `OverflowBehavior` setting. |
| `OverfundingPolicy::AcceptAll` | Accepts the full payment; `funded` may exceed the total and the surplus is distributed pro-rata to recipients at release time. |
| `OverfundingPolicy::ReturnSurplus` | Credits only the remaining amount needed to reach the invoice total and immediately refunds the excess back to the payer. |

- **When editable:** only callable by `invoice.creator` (with `creator.require_auth()`) while the contract is unpaused, `invoice.status == InvoiceStatus::Pending`, and `invoice.funded == 0`. Once any payment has been credited, changes are rejected.
- **Pre-payment inspection:** call `get_overfunding_policy(invoice_id)` before constructing a payment transaction to determine whether excess amounts will be rejected, retained for pro-rata distribution, or returned immediately.

### `get_cancellation_cooldown` / `get_creator_cooldown` / `get_creator_cooldown_status`

```rust
pub fn get_cancellation_cooldown(env: Env) -> u64
pub fn get_creator_cooldown(env: Env, creator: Address) -> u64
pub fn get_creator_cooldown_status(env: Env, creator: Address) -> CreatorCooldownStatus
```

Inspects cancellation cooldown rules and per-creator state in **ledger sequence units** (`u64`):

- `get_cancellation_cooldown()` returns the globally configured duration applied after a creator cancels an invoice (`0` means cooldowns are disabled).
- `get_creator_cooldown(creator)` returns the ledger sequence at which `creator`'s cooldown expires (`0` if never triggered).
- `get_creator_cooldown_status(creator)` combines both values with `env.ledger().sequence()` into a `CreatorCooldownStatus { cooldown_ledgers, cooldown_until_ledger, current_ledger, is_active, remaining_ledgers }` preflight struct so clients can cleanly distinguish a non-zero global duration (`cooldown_ledgers > 0`) from an actually active creator block (`is_active == true`, i.e. `cooldown_until_ledger > 0 && current_ledger < cooldown_until_ledger`). Once `current_ledger >= cooldown_until_ledger`, `is_active` is `false` and `remaining_ledgers` is `0`.

---

*This document reflects the contract as of Wave 6 (commit `7942de8`). Update this file when new entry points are added.*
