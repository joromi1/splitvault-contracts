//! Invoice Escrow Contract — SplitVault
//!
//! Provides on-chain invoice escrow with:
//! - Multi-payer deposit aggregation
//! - Automatic fund release when fully funded
//! - Deadline-based refund fallback
//! - **Upgradable admin authority** via a two-step `transfer_admin` flow
//!
//! # Admin Transfer Flow
//!
//! The current admin calls [`InvoiceEscrowContract::transfer_admin`] to propose
//! a new admin address. The proposed address must then call
//! [`InvoiceEscrowContract::accept_admin`] to complete the handover. The current
//! admin can cancel the pending proposal at any time via
//! [`InvoiceEscrowContract::cancel_transfer`]. This prevents accidental or
//! malicious lock-out by ensuring the new admin actively confirms the transfer.
//!
//! # Blacklist Recovery Policy
//!
//! A blacklist entry that has been finalised with `upheld == true` blocks the
//! payer from depositing. Because finalisation is terminal, an administrative
//! error (or an obsolete ban) can only be corrected through
//! [`InvoiceEscrowContract::retire_blacklist`]. Retirement is admin-only, only
//! applies to entries that are finalised and upheld, and restores the payer's
//! eligibility (`is_payer_blacklisted` returns `false`). The prior outcome is
//! preserved: the entry is marked `retired` and kept in persistent storage, and
//! a retirement record is appended to the payer's history so the original
//! upheld decision remains auditable.
//!
//! # Public Rust Library Exports (Issue #291)
//!
//! External Rust consumers and integration tests can import the contract,
//! generated client, error enum, and data types from the crate root
//! (`invoice_escrow::Error`, `invoice_escrow::EscrowInvoice`,
//! `invoice_escrow::EscrowStatus`, etc.) or via the [`errors`] and [`types`]
//! modules.

#![no_std]

pub mod errors;
pub mod types;

#[cfg(test)]
mod test;

pub use errors::Error;
pub use types::{
    AdminTransferAcceptedEvent, AdminTransferCancelledEvent, AdminTransferProposedEvent,
    BlacklistEntry, BlacklistRetirement, EscrowInvoice, EscrowReleased, EscrowStatus,
    InvoiceCreatedEvent,
};
use soroban_sdk::{contract, contractimpl, symbol_short, token, Address, BytesN, Env, Symbol, Vec};

// ---------------------------------------------------------------------------
// Storage key helpers
// ---------------------------------------------------------------------------

/// Instance storage: the current contract admin.
fn admin_key() -> Symbol {
    symbol_short!("admin")
}

/// Instance storage: the pending (proposed) admin awaiting acceptance.
fn pending_admin_key() -> Symbol {
    symbol_short!("pend_adm")
}

/// Instance storage: monotonic invoice counter.
fn counter_key() -> Symbol {
    symbol_short!("counter")
}

/// Persistent storage: per-invoice record keyed by `(escrow, id)`.
fn invoice_key(id: u64) -> (Symbol, u64) {
    (symbol_short!("escrow"), id)
}

/// Persistent storage: per-payer per-invoice deposit total.
fn deposit_key(id: u64, payer: &Address) -> (Symbol, u64, Address) {
    (symbol_short!("deposit"), id, payer.clone())
}

/// Persistent storage: blacklist entry for a payer.
fn blacklist_key(payer: &Address) -> (Symbol, Address) {
    (symbol_short!("blacklist"), payer.clone())
}

/// Persistent storage: append-only history of retired blacklist outcomes.
fn blacklist_history_key(payer: &Address) -> (Symbol, Address) {
    (symbol_short!("bl_hist"), payer.clone())
}

/// Instance storage: reentrancy lock flag.
fn lock_key() -> Symbol {
    symbol_short!("lock")
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Number of ledgers during which a blacklisted payer can submit an appeal.
/// ~30 minutes at 5s ledger close time.
const APPEAL_WINDOW_LEDGERS: u32 = 360;

/// Minimum partial deposit amount in stroops (1 XLM = 10_000_000 stroops).
/// Prevents dust-spam attacks where an attacker floods the contract with
/// 1-stroop deposits from thousands of addresses, bloating storage and
/// exhausting refund instruction budgets.
const MIN_DEPOSIT_AMOUNT: i128 = 1_000_000;

/// Maximum number of payer addresses that may be passed to
/// [`InvoiceEscrowContract::refund`] in a single call.
///
/// Refund work is bounded per call so that instruction budgets stay
/// predictable. Larger payer sets must be split across multiple calls;
/// consecutive capped batches are supported because the invoice only
/// transitions to `Refunded` once every recorded deposit has been returned.
pub const MAX_REFUND_BATCH: u32 = 50;

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Load the stored admin and enforce host-level authorization.
///
/// Authorization is enforced by the host via [`Address::require_auth`] on the
/// stored admin address. A caller that is not the admin therefore fails with a
/// host authorization error (the invocation aborts) rather than a typed
/// [`Error::NotAdmin`] value. Callers that need a typed error must check the
/// admin address themselves before invoking this helper.
///
/// # Panics
/// Panics with `"not initialized"` if the contract has not been initialized.
fn require_admin(env: &Env) -> Address {
    let admin: Address = env
        .storage()
        .instance()
        .get(&admin_key())
        .expect("not initialized");
    admin.require_auth();
    admin
}

/// Acquire the reentrancy lock. Returns `Err(Error::Reentrancy)` if already locked.
fn acquire_lock(env: &Env) -> Result<(), Error> {
    if env
        .storage()
        .instance()
        .get::<_, bool>(&lock_key())
        .unwrap_or(false)
    {
        return Err(Error::Reentrancy);
    }
    env.storage().instance().set(&lock_key(), &true);
    Ok(())
}

/// Release the reentrancy lock.
fn release_lock(env: &Env) {
    env.storage().instance().set(&lock_key(), &false);
}

fn get_invoice(env: &Env, id: u64) -> Result<EscrowInvoice, Error> {
    env.storage()
        .persistent()
        .get(&invoice_key(id))
        .ok_or(Error::InvoiceNotFound)
}

fn save_invoice(env: &Env, id: u64, invoice: &EscrowInvoice) {
    env.storage().persistent().set(&invoice_key(id), invoice);
}

// ---------------------------------------------------------------------------
// Event helpers
// ---------------------------------------------------------------------------

/// Topics: `(escrow, adm_prop)` — Data: `(current_admin, proposed_admin, ledger)`
fn emit_admin_transfer_proposed(env: &Env, current: &Address, proposed: &Address) {
    env.events().publish(
        (symbol_short!("escrow"), symbol_short!("adm_prop")),
        (current.clone(), proposed.clone(), env.ledger().sequence()),
    );
}

/// Topics: `(escrow, adm_acpt)` — Data: `(new_admin, ledger)`
fn emit_admin_transfer_accepted(env: &Env, new_admin: &Address) {
    env.events().publish(
        (symbol_short!("escrow"), symbol_short!("adm_acpt")),
        (new_admin.clone(), env.ledger().sequence()),
    );
}

/// Topics: `(escrow, adm_cncl)` — Data: `(admin, cancelled_pending, ledger)`
fn emit_admin_transfer_cancelled(env: &Env, admin: &Address, cancelled: &Address) {
    env.events().publish(
        (symbol_short!("escrow"), symbol_short!("adm_cncl")),
        (admin.clone(), cancelled.clone(), env.ledger().sequence()),
    );
}

/// Topics: `(escrow, created, id)` — Data: `(creator, token, total_amount, deadline)`
fn emit_invoice_created(
    env: &Env,
    id: u64,
    creator: &Address,
    token: &Address,
    total: i128,
    deadline: u64,
) {
    env.events().publish(
        (symbol_short!("escrow"), symbol_short!("created"), id),
        (creator.clone(), token.clone(), total, deadline),
    );
}

/// Topics: `(escrow, deposited, id)` — Data: `(payer, amount, funded_so_far)`
fn emit_deposited(env: &Env, id: u64, payer: &Address, amount: i128, funded: i128) {
    env.events().publish(
        (symbol_short!("escrow"), symbol_short!("deposited"), id),
        (payer.clone(), amount, funded),
    );
}

/// Publish the legacy release event followed by the structured release event.
fn emit_released(env: &Env, id: u64, recipient: &Address, total: i128) {
    env.events().publish(
        (symbol_short!("escrow"), symbol_short!("released"), id),
        total,
    );
    env.events().publish(
        (symbol_short!("escrow"), symbol_short!("released")),
        EscrowReleased {
            invoice_id: id,
            recipient: recipient.clone(),
            amount: total,
        },
    );
}

/// Topics: `(escrow, refunded, id)` — Data: (payer, amount)
///
/// Per-payer transfer event emitted for every refunded deposit.
fn emit_refunded(env: &Env, id: u64, payer: &Address, amount: i128) {
    env.events().publish(
        (symbol_short!("escrow"), symbol_short!("refunded"), id),
        (payer.clone(), amount),
    );
}

/// Topics: `(escrow, ref_cmpl, id)` — Data: total_refunded
///
/// Invoice-level completion event emitted exactly once, when the final refund
/// batch transitions the invoice into `Refunded`. Distinct from the per-payer
/// [`emit_refunded`] transfer events so indexers can detect completion without
/// polling storage.
fn emit_refund_completed(env: &Env, id: u64, total_refunded: i128) {
    env.events().publish(
        (symbol_short!("escrow"), symbol_short!("ref_cmpl"), id),
        total_refunded,
    );
}

/// Topics: `(blacklist, bl_add)` — Data: `(payer, reason_hash, banned_at)`
fn emit_payer_blacklisted(env: &Env, payer: &Address, reason_hash: &BytesN<32>, banned_at: u64) {
    env.events().publish(
        (symbol_short!("blacklist"), symbol_short!("bl_add")),
        (payer.clone(), reason_hash.clone(), banned_at),
    );
}

/// Topics: `(blacklist, appeal)` — Data: `(payer, appeal_hash)`
fn emit_appeal_submitted(env: &Env, payer: &Address, appeal_hash: &BytesN<32>) {
    env.events().publish(
        (symbol_short!("blacklist"), symbol_short!("appeal")),
        (payer.clone(), appeal_hash.clone()),
    );
}

/// Topics: `(blacklist, bl_fin)` — Data: `(payer, upheld)`
fn emit_blacklist_finalised(env: &Env, payer: &Address, upheld: bool) {
    env.events().publish(
        (symbol_short!("blacklist"), symbol_short!("bl_fin")),
        (payer.clone(), upheld),
    );
}

/// Topics: `(blacklist, bl_ret)` — Data: `(payer, reason_hash, ledger)`
fn emit_blacklist_retired(env: &Env, payer: &Address, reason_hash: &BytesN<32>) {
    env.events().publish(
        (symbol_short!("blacklist"), symbol_short!("bl_ret")),
        (payer.clone(), reason_hash.clone(), env.ledger().sequence()),
    );
}

/// Topics: `(escrow, cancelled)` — Data: `invoice_id`
///
/// Emitted by [`InvoiceEscrowContract::cancel_invoice`] so off-chain indexers
/// and notification webhooks can detect cancellations without polling storage.
fn emit_cancelled(env: &Env, invoice_id: u64) {
    env.events().publish(
        (symbol_short!("escrow"), symbol_short!("cancelled")),
        invoice_id,
    );
}

// ---------------------------------------------------------------------------
// Contract
// ---------------------------------------------------------------------------

#[contract]
pub struct InvoiceEscrowContract;

#[contractimpl]
impl InvoiceEscrowContract {
    // -----------------------------------------------------------------------
    // Lifecycle
    // -----------------------------------------------------------------------

    /// Initialize the contract. May only be called once.
    ///
    /// # Arguments
    /// * `admin` — Initial contract administrator.
    ///
    /// # Errors
    /// * [`Error::AlreadyInitialized`] if the contract has already been set up.
    pub fn initialize(env: Env, admin: Address) -> Result<(), Error> {
        if env.storage().instance().has(&admin_key()) {
            return Err(Error::AlreadyInitialized);
        }
        admin.require_auth();
        env.storage().instance().set(&admin_key(), &admin);
        env.storage().instance().set(&counter_key(), &0u64);
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Admin authority transfer — two-step handover
    // -----------------------------------------------------------------------

    /// **Step 1 of 2**: Propose a new admin address.
    ///
    /// The current admin authenticates and records `new_admin` as the pending
    /// replacement. No authority is transferred yet — the `new_admin` must call
    /// [`Self::accept_admin`] to complete the handover.
    ///
    /// Calling `transfer_admin` a second time with a different address replaces
    /// any existing pending proposal (useful to correct a typo without having
    /// to cancel first).
    ///
    /// # Arguments
    /// * `new_admin` — The address being proposed as the next admin.
    ///
    /// # Errors
    /// * [`Error::NotAdmin`] if the caller is not the current admin
    ///   (enforced via `require_auth` on the stored admin address).
    /// * [`Error::NotInitialized`] if the contract has not been initialized.
    pub fn transfer_admin(env: Env, new_admin: Address) -> Result<(), Error> {
        if !env.storage().instance().has(&admin_key()) {
            return Err(Error::NotInitialized);
        }
        let current_admin = require_admin(&env);
        env.storage()
            .instance()
            .set(&pending_admin_key(), &new_admin);
        emit_admin_transfer_proposed(&env, &current_admin, &new_admin);
        Ok(())
    }

    /// **Step 2 of 2**: Accept the pending admin proposal.
    ///
    /// The `new_admin` address that was proposed via [`Self::transfer_admin`]
    /// authenticates here, completing the handover. The pending proposal is
    /// cleared and the caller becomes the new admin.
    ///
    /// # Errors
    /// * [`Error::NoPendingAdmin`] if there is no outstanding proposal.
    /// * [`Error::Unauthorized`] if the caller is not the proposed admin
    ///   (enforced via `require_auth` on the pending admin address).
    pub fn accept_admin(env: Env) -> Result<(), Error> {
        let pending: Address = env
            .storage()
            .instance()
            .get(&pending_admin_key())
            .ok_or(Error::NoPendingAdmin)?;
        pending.require_auth();
        env.storage().instance().set(&admin_key(), &pending);
        env.storage().instance().remove(&pending_admin_key());
        emit_admin_transfer_accepted(&env, &pending);
        Ok(())
    }

    /// Cancel a pending admin transfer proposal.
    ///
    /// Only the current admin can cancel. The pending proposal is cleared
    /// without changing the current admin.
    ///
    /// # Errors
    /// * [`Error::NotAdmin`] if the caller is not the current admin.
    /// * [`Error::NoPendingAdmin`] if there is no outstanding proposal to cancel.
    pub fn cancel_transfer(env: Env) -> Result<(), Error> {
        if !env.storage().instance().has(&admin_key()) {
            return Err(Error::NotInitialized);
        }
        let admin = require_admin(&env);
        let pending: Address = env
            .storage()
            .instance()
            .get(&pending_admin_key())
            .ok_or(Error::NoPendingAdmin)?;
        env.storage().instance().remove(&pending_admin_key());
        emit_admin_transfer_cancelled(&env, &admin, &pending);
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Admin read-only queries
    // -----------------------------------------------------------------------

    /// Return the current admin address.
    ///
    /// # Errors
    /// * [`Error::NotInitialized`] if the contract has not been initialized.
    pub fn get_admin(env: Env) -> Result<Address, Error> {
        env.storage()
            .instance()
            .get(&admin_key())
            .ok_or(Error::NotInitialized)
    }

    /// Return the pending (proposed) admin address, if any.
    ///
    /// Returns `None` when no transfer is in progress.
    pub fn get_pending_admin(env: Env) -> Option<Address> {
        env.storage().instance().get(&pending_admin_key())
    }

    // -----------------------------------------------------------------------
    // Escrow — invoice management
    // -----------------------------------------------------------------------

    /// Create a new escrow invoice.
    ///
    /// # Arguments
    /// * `creator`      — Address that creates and owns this invoice.
    /// * `token`        — Token contract (e.g. USDC).
    /// * `total_amount` — Total amount needed to fully fund the invoice.
    /// * `deadline`     — Unix timestamp after which refunds are available. May
    ///                    equal the current ledger timestamp.
    ///
    /// Returns the new invoice ID.
    ///
    /// # Errors
    /// * [`Error::NotInitialized`]   — Contract not initialized.
    /// * [`Error::InvalidTotalAmount`] — `total_amount` ≤ 0.
    /// * [`Error::DeadlinePassed`] — `deadline` precedes the current ledger timestamp.
    pub fn create_invoice(
        env: Env,
        creator: Address,
        token: Address,
        total_amount: i128,
        deadline: u64,
    ) -> Result<u64, Error> {
        if !env.storage().instance().has(&admin_key()) {
            return Err(Error::NotInitialized);
        }
        if total_amount <= 0 {
            return Err(Error::InvalidTotalAmount);
        }
        if deadline < env.ledger().timestamp() {
            return Err(Error::DeadlinePassed);
        }
        creator.require_auth();

        let id: u64 = env.storage().instance().get(&counter_key()).unwrap_or(0u64);
        let next_id = id.checked_add(1).expect("invoice counter overflow");
        env.storage().instance().set(&counter_key(), &next_id);

        let invoice = EscrowInvoice {
            creator: creator.clone(),
            token,
            total_amount,
            funded_amount: 0,
            deadline,
            status: EscrowStatus::Pending,
        };
        save_invoice(&env, id, &invoice);
        emit_invoice_created(&env, id, &creator, &invoice.token, total_amount, deadline);
        Ok(id)
    }

    /// Deposit funds toward an invoice.
    ///
    /// Transfers `amount` of the invoice token from `payer` to this contract.
    /// If the deposit completes funding the invoice, the funds are immediately
    /// released to the creator (auto-release on full funding).
    ///
    /// Partial deposits must meet the minimum. Any positive deposit that exactly
    /// covers the remaining balance can complete funding.
    ///
    /// Blacklisted payers (finalised + upheld) are blocked from depositing.
    ///
    /// # Errors
    /// * [`Error::InvoiceNotFound`]    — Unknown invoice ID.
    /// * [`Error::InvalidStatus`]      — Invoice is not `Pending` or `Active`.
    /// * [`Error::DeadlinePassed`]     — Deposit window has closed.
    /// * [`Error::InvalidAmount`]      — `amount` ≤ 0.
    /// * [`Error::DepositTooSmall`]    — A partial deposit is below the minimum threshold.
    /// * [`Error::OverFunded`]         — Deposit would exceed `total_amount`.
    /// * [`Error::PayerBlacklisted`]   — Payer is finalised-blacklisted.
    /// * [`Error::Reentrancy`]         — Reentrant call detected.
    pub fn deposit(env: Env, payer: Address, invoice_id: u64, amount: i128) -> Result<(), Error> {
        acquire_lock(&env)?;

        if amount <= 0 {
            release_lock(&env);
            return Err(Error::InvalidAmount);
        }
        payer.require_auth();

        // Block finalised-blacklisted payers.
        if let Some(entry) = env
            .storage()
            .persistent()
            .get::<_, BlacklistEntry>(&blacklist_key(&payer))
        {
            if entry.finalised && entry.upheld {
                release_lock(&env);
                return Err(Error::PayerBlacklisted);
            }
        }

        let mut invoice = match get_invoice(&env, invoice_id) {
            Ok(inv) => inv,
            Err(e) => {
                release_lock(&env);
                return Err(e);
            }
        };

        if invoice.status != EscrowStatus::Pending && invoice.status != EscrowStatus::Active {
            release_lock(&env);
            return Err(Error::InvalidStatus);
        }
        if env.ledger().timestamp() > invoice.deadline {
            release_lock(&env);
            return Err(Error::DeadlinePassed);
        }
        let remaining = invoice.total_amount - invoice.funded_amount;
        if amount > remaining {
            release_lock(&env);
            return Err(Error::OverFunded);
        }
        if amount < MIN_DEPOSIT_AMOUNT && amount < remaining {
            release_lock(&env);
            return Err(Error::DepositTooSmall);
        }
        let new_funded = invoice.funded_amount + amount;

        // Pull funds from payer into the contract.
        let token_client = token::Client::new(&env, &invoice.token);
        token_client.transfer(&payer, &env.current_contract_address(), &amount);

        // Record per-payer contribution.
        let prev: i128 = env
            .storage()
            .persistent()
            .get(&deposit_key(invoice_id, &payer))
            .unwrap_or(0);
        env.storage()
            .persistent()
            .set(&deposit_key(invoice_id, &payer), &(prev + amount));

        invoice.funded_amount = new_funded;
        invoice.status = EscrowStatus::Active;

        emit_deposited(&env, invoice_id, &payer, amount, new_funded);

        // Auto-release on full funding.
        if amount == remaining {
            let total = invoice.total_amount;
            let creator = invoice.creator.clone();
            invoice.status = EscrowStatus::Released;
            save_invoice(&env, invoice_id, &invoice);
            token_client.transfer(&env.current_contract_address(), &creator, &total);
            emit_released(&env, invoice_id, &creator, total);
        } else {
            save_invoice(&env, invoice_id, &invoice);
        }

        release_lock(&env);
        Ok(())
    }

    /// Release funds to the creator once the invoice is fully funded.
    ///
    /// Anyone may call this after the invoice reaches `total_amount`. Useful
    /// if auto-release did not fire (e.g. due to separate partial deposits).
    ///
    /// # Errors
    /// * [`Error::InvoiceNotFound`]    — Unknown invoice ID.
    /// * [`Error::InvalidStatus`]      — Invoice was already released/refunded/cancelled.
    /// * [`Error::InsufficientFunding`] — Not fully funded yet.
    /// * [`Error::Reentrancy`]         — Reentrant call detected.
    pub fn release(env: Env, invoice_id: u64) -> Result<(), Error> {
        acquire_lock(&env)?;

        let mut invoice = match get_invoice(&env, invoice_id) {
            Ok(inv) => inv,
            Err(e) => {
                release_lock(&env);
                return Err(e);
            }
        };

        if invoice.status == EscrowStatus::Released
            || invoice.status == EscrowStatus::Refunded
            || invoice.status == EscrowStatus::Cancelled
        {
            release_lock(&env);
            return Err(Error::InvalidStatus);
        }
        if invoice.funded_amount < invoice.total_amount {
            release_lock(&env);
            return Err(Error::InsufficientFunding);
        }

        let total = invoice.total_amount;
        let creator = invoice.creator.clone();
        invoice.status = EscrowStatus::Released;
        save_invoice(&env, invoice_id, &invoice);

        let token_client = token::Client::new(&env, &invoice.token);
        token_client.transfer(&env.current_contract_address(), &creator, &total);
        emit_released(&env, invoice_id, &creator, total);

        release_lock(&env);
        Ok(())
    }

    /// Refund all depositors after the deadline passes without full funding.
    ///
    /// Iterates over `payers` and returns each payer's recorded deposit.
    /// Callable by anyone once the deadline has passed and the invoice is not
    /// already released.
    ///
    /// Because an invoice may have many payers, callers can refund them in
    /// multiple batches: pass a subset of depositors per call.  The invoice
    /// status remains `Active` (or `Pending`) while deposits remain outstanding
    /// and transitions to `Refunded` only once `funded_amount` reaches zero,
    /// i.e. every recorded deposit has been returned.  This prevents the first
    /// batch from permanently locking out subsequent batches.
    /// Legacy invoices marked `Refunded` early can still refund outstanding
    /// deposits.
    ///
    /// Each call accepts at most [`MAX_REFUND_BATCH`] payer addresses. Larger
    /// payer sets must be split across consecutive calls; consecutive capped
    /// batches are supported and each batch is processed independently.
    ///
    /// # Arguments
    /// * `invoice_id` — Target invoice.
    /// * `payers`     — List of payer addresses to refund in this call. Must
    ///   contain at most [`MAX_REFUND_BATCH`] entries.
    ///
    /// # Errors
    /// * [`Error::InvoiceNotFound`]    — Unknown invoice ID.
    /// * [`Error::InvalidStatus`]      — Invoice was released or cancelled, or
    ///   was marked refunded and this batch has no outstanding deposits.
    /// * [`Error::DeadlineNotPassed`]  — Deadline has not expired yet.
    /// * [`Error::RefundBatchTooLarge`] — `payers` exceeds [`MAX_REFUND_BATCH`].
    /// * [`Error::Reentrancy`]         — Reentrant call detected.
    pub fn refund(env: Env, invoice_id: u64, payers: Vec<Address>) -> Result<(), Error> {
        acquire_lock(&env)?;

        if payers.len() > MAX_REFUND_BATCH {
            release_lock(&env);
            return Err(Error::RefundBatchTooLarge);
        }

        let mut invoice = match get_invoice(&env, invoice_id) {
            Ok(inv) => inv,
            Err(e) => {
                release_lock(&env);
                return Err(e);
            }
        };

        if invoice.status == EscrowStatus::Released || invoice.status == EscrowStatus::Cancelled {
            release_lock(&env);
            return Err(Error::InvalidStatus);
        }
        if env.ledger().timestamp() <= invoice.deadline {
            release_lock(&env);
            return Err(Error::DeadlineNotPassed);
        }

        let token_client = token::Client::new(&env, &invoice.token);
        let mut refunded_total: i128 = 0;
        let mut refunded_deposit = false;
        for payer in payers.iter() {
            let amount: i128 = env
                .storage()
                .persistent()
                .get(&deposit_key(invoice_id, &payer))
                .unwrap_or(0);
            if amount > 0 {
                env.storage()
                    .persistent()
                    .remove(&deposit_key(invoice_id, &payer));
                token_client.transfer(&env.current_contract_address(), &payer, &amount);
                // Issue #42: decrement funded_amount so the contract tracks
                // how much remains to be refunded across batches.
                invoice.funded_amount = invoice.funded_amount.saturating_sub(amount);
                refunded_total = refunded_total.saturating_add(amount);
                refunded_deposit = true;
                emit_refunded(&env, invoice_id, &payer, amount);
            }
        }

        if invoice.status == EscrowStatus::Refunded && !refunded_deposit {
            release_lock(&env);
            return Err(Error::InvalidStatus);
        }

        // Issue #42: only mark the invoice as fully refunded once all recorded
        // deposits have been returned.  While deposits remain outstanding the
        // status stays at its current value so subsequent batch calls are not
        // rejected by the InvalidStatus guard above.
        if invoice.funded_amount == 0 {
            invoice.status = EscrowStatus::Refunded;
            save_invoice(&env, invoice_id, &invoice);
            // Issue #228: emit exactly one invoice-level completion event when
            // the invoice crosses into Refunded (the final batch).
            emit_refund_completed(&env, invoice_id, refunded_total);
        } else {
            save_invoice(&env, invoice_id, &invoice);
        }

        release_lock(&env);
        Ok(())
    }

    /// Cancel an invoice. Only the admin may cancel.
    ///
    /// Transitions the invoice to `Cancelled`. If funds are held they must be
    /// refunded separately via [`Self::refund`] (or admin-driven recovery) since
    /// this call does not transfer tokens, avoiding unbounded iteration over
    /// unknown payers.
    ///
    /// # Authorization
    /// The admin is authenticated by the host via `require_auth` on the stored
    /// admin address. A non-admin caller therefore fails with a host
    /// authorization error (the invocation aborts) rather than a typed
    /// [`Error::NotAdmin`] value.
    ///
    /// # Errors
    /// * [`Error::NotInitialized`]  — Contract has not been initialized.
    /// * [`Error::InvoiceNotFound`] — Unknown invoice ID.
    /// * [`Error::InvalidStatus`]   — Invoice not in a cancellable state.
    pub fn cancel_invoice(env: Env, invoice_id: u64) -> Result<(), Error> {
        if !env.storage().instance().has(&admin_key()) {
            return Err(Error::NotInitialized);
        }
        require_admin(&env);
        let mut invoice = get_invoice(&env, invoice_id)?;
        if invoice.status == EscrowStatus::Released
            || invoice.status == EscrowStatus::Refunded
            || invoice.status == EscrowStatus::Cancelled
        {
            return Err(Error::InvalidStatus);
        }
        invoice.status = EscrowStatus::Cancelled;
        save_invoice(&env, invoice_id, &invoice);
        emit_cancelled(&env, invoice_id);
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Payer blacklist
    // -----------------------------------------------------------------------

    /// Blacklist a payer, preventing them from depositing into any invoice.
    ///
    /// Only the contract admin can blacklist a payer. The blacklist entry
    /// starts with `finalised: false`, giving the payer a window to submit
    /// an appeal via [`Self::submit_appeal`].
    ///
    /// # Arguments
    /// * `admin` — Contract admin address (must authenticate).
    /// * `payer` — Address to blacklist.
    /// * `reason_hash` — 32-byte hash describing the reason for the blacklist.
    ///
    /// # Events
    /// Emits `("blacklist", "bl_add")` with `(payer, reason_hash, banned_at)`.
    ///
    /// # Errors
    /// * [`Error::NotAdmin`] if caller is not the admin.
    /// * [`Error::NotInitialized`] if contract is not initialized.
    pub fn blacklist_payer(
        env: Env,
        admin: Address,
        payer: Address,
        reason_hash: BytesN<32>,
    ) -> Result<(), Error> {
        if !env.storage().instance().has(&admin_key()) {
            return Err(Error::NotInitialized);
        }
        let stored_admin: Address = env.storage().instance().get(&admin_key()).unwrap();
        if admin != stored_admin {
            return Err(Error::NotAdmin);
        }
        admin.require_auth();

        let now = env.ledger().timestamp();
        let entry = BlacklistEntry {
            banned_at: now,
            ban_ledger: env.ledger().sequence(),
            appeal_hash: None,
            finalised: false,
            upheld: false,
            reason_hash: reason_hash.clone(),
        };
        env.storage()
            .persistent()
            .set(&blacklist_key(&payer), &entry);
        emit_payer_blacklisted(&env, &payer, &reason_hash, now);
        Ok(())
    }

    /// Submit an appeal against a blacklist entry.
    ///
    /// Only the blacklisted payer may call this, and only within
    /// `APPEAL_WINDOW_LEDGERS` ledgers of being blacklisted. The appeal
    /// hash should be a commitment to the appeal justification (revealed
    /// off-chain if needed).
    ///
    /// # Arguments
    /// * `payer` — The blacklisted payer (must authenticate).
    /// * `invoice_id` — An invoice ID for context (logged in event).
    /// * `appeal_hash` — 32-byte hash of the appeal justification.
    ///
    /// # Events
    /// Emits `("blacklist", "appeal")` with `(payer, appeal_hash)`.
    ///
    /// # Errors
    /// * [`Error::NotBlacklisted`] if payer has no blacklist entry.
    /// * [`Error::AppealWindowExpired`] if the appeal window has passed.
    /// * [`Error::AlreadyFinalised`] if the blacklist is already finalised.
    /// * [`Error::NotBlacklistedPayer`] if caller is not the blacklisted payer.
    pub fn submit_appeal(
        env: Env,
        payer: Address,
        invoice_id: u64,
        appeal_hash: BytesN<32>,
    ) -> Result<(), Error> {
        payer.require_auth();

        let mut entry: BlacklistEntry = env
            .storage()
            .persistent()
            .get(&blacklist_key(&payer))
            .ok_or(Error::NotBlacklisted)?;

        if entry.finalised {
            return Err(Error::AlreadyFinalised);
        }

        // Check appeal window using precise ledger sequence numbers.
        // The appeal must be submitted within APPEAL_WINDOW_LEDGERS ledgers of
        // the ban, eliminating drift from variable ledger close times.
        let current_ledger = env.ledger().sequence();
        let appeal_deadline = entry.ban_ledger.saturating_add(APPEAL_WINDOW_LEDGERS);
        if current_ledger > appeal_deadline {
            return Err(Error::AppealWindowExpired);
        }

        entry.appeal_hash = Some(appeal_hash.clone());
        env.storage()
            .persistent()
            .set(&blacklist_key(&payer), &entry);
        emit_appeal_submitted(&env, &payer, &appeal_hash);

        // Log invoice context in event
        env.events()
            .publish((symbol_short!("appeal"), invoice_id), payer);
        Ok(())
    }

    /// Finalise a blacklist entry — either uphold the ban or reinstate the payer.
    ///
    /// Only the admin may call this. If `uphold` is `true`, the blacklist
    /// entry is finalised and the payer remains blocked. If `uphold` is
    /// `false`, the blacklist entry is removed entirely and the payer is
    /// reinstated.
    ///
    /// # Arguments
    /// * `admin` — Contract admin (must authenticate).
    /// * `payer` — The blacklisted payer to finalise.
    /// * `uphold` — `true` to keep the ban, `false` to reinstate.
    ///
    /// # Events
    /// Emits `("blacklist", "bl_fin")` with `(payer, upheld)`.
    ///
    /// # Errors
    /// * [`Error::NotAdmin`] if caller is not the admin.
    /// * [`Error::NotBlacklisted`] if payer has no blacklist entry.
    /// * [`Error::AlreadyFinalised`] if already finalised.
    pub fn finalise_blacklist(
        env: Env,
        admin: Address,
        payer: Address,
        uphold: bool,
    ) -> Result<(), Error> {
        if !env.storage().instance().has(&admin_key()) {
            return Err(Error::NotInitialized);
        }
        let stored_admin: Address = env.storage().instance().get(&admin_key()).unwrap();
        if admin != stored_admin {
            return Err(Error::NotAdmin);
        }
        admin.require_auth();

        let mut entry: BlacklistEntry = env
            .storage()
            .persistent()
            .get(&blacklist_key(&payer))
            .ok_or(Error::NotBlacklisted)?;

        if entry.finalised {
            return Err(Error::AlreadyFinalised);
        }

        if uphold {
            entry.finalised = true;
            entry.upheld = true;
            env.storage()
                .persistent()
                .set(&blacklist_key(&payer), &entry);
        } else {
            // Reinstate: remove the blacklist entry.
            env.storage().persistent().remove(&blacklist_key(&payer));
        }

        emit_blacklist_finalised(&env, &payer, uphold);
        Ok(())
    }

    /// Retire a finalised, upheld blacklist entry (administrative recovery).
    ///
    /// This is the documented recovery path for mistaken or obsolete bans.
    /// Only the admin may call it, and only for entries that are already
    /// finalised with `upheld == true`. The active ban is cleared so
    /// [`Self::is_payer_blacklisted`] returns `false`, while the prior outcome
    /// is preserved: the entry is marked `retired` (keeping `upheld` and
    /// `reason_hash`) and a retirement record is appended to the payer's
    /// history.
    ///
    /// # Arguments
    /// * `admin` — Contract admin (must authenticate).
    /// * `payer` — The blacklisted payer whose ban is being retired.
    ///
    /// # Events
    /// Emits `("blacklist", "bl_ret")` with `(payer, reason_hash, ledger)`.
    ///
    /// # Errors
    /// * [`Error::NotInitialized`] if contract is not initialized.
    /// * [`Error::NotAdmin`] if caller is not the admin.
    /// * [`Error::NotBlacklisted`] if payer has no blacklist entry.
    /// * [`Error::InvalidStatus`] if the entry is not finalised and upheld.
    pub fn retire_blacklist(
        env: Env,
        admin: Address,
        payer: Address,
    ) -> Result<(), Error> {
        if !env.storage().instance().has(&admin_key()) {
            return Err(Error::NotInitialized);
        }
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&admin_key())
            .unwrap();
        if admin != stored_admin {
            return Err(Error::NotAdmin);
        }
        admin.require_auth();

        let mut entry: BlacklistEntry = env
            .storage()
            .persistent()
            .get(&blacklist_key(&payer))
            .ok_or(Error::NotBlacklisted)?;

        if !entry.finalised || !entry.upheld {
            return Err(Error::InvalidStatus);
        }

        // Preserve the prior outcome in append-only history.
        let mut history: Vec<BlacklistEntry> = env
            .storage()
            .persistent()
            .get(&blacklist_history_key(&payer))
            .unwrap_or_else(|| Vec::new(&env));
        history.push_back(entry.clone());
        env.storage()
            .persistent()
            .set(&blacklist_history_key(&payer), &history);

        // Clear the active ban while keeping the outcome on record.
        entry.retired = true;
        env.storage()
            .persistent()
            .set(&blacklist_key(&payer), &entry);

        emit_blacklist_retired(&env, &payer, &entry.reason_hash);
        Ok(())
    }

    /// Pay an invoice — delegates to [`Self::deposit`] which checks the
    /// payer blacklist before processing.
    ///
    /// If the payer is blacklisted (`finalised` and `upheld`), the
    /// call returns [`Error::PayerBlacklisted`].
    ///
    /// # Arguments
    /// * `payer` — Address making the payment (must authenticate).
    /// * `invoice_id` — Target invoice ID.
    /// * `amount` — Amount to pay toward the invoice.
    ///
    /// # Errors
    /// * [`Error::PayerBlacklisted`] — Payer is on the blacklist and
    ///   the entry is finalised with `upheld: true`.
    /// * See [`Self::deposit`] for all other errors.
    pub fn pay_invoice(
        env: Env,
        payer: Address,
        invoice_id: u64,
        amount: i128,
    ) -> Result<(), Error> {
        Self::deposit(env, payer, invoice_id, amount)
    }

    // -----------------------------------------------------------------------
    // Read-only queries
    // -----------------------------------------------------------------------

    /// Return the full invoice record.
    ///
    /// # Errors
    /// * [`Error::InvoiceNotFound`] — Unknown invoice ID.
    pub fn get_invoice(env: Env, invoice_id: u64) -> Result<EscrowInvoice, Error> {
        get_invoice(&env, invoice_id)
    }

    /// Return the current locked balance held in escrow for a given invoice.
    ///
    /// This is a read-only view function — it performs no state mutations.
    /// Returns `0` when no escrow entry exists for `invoice_id` (i.e. the
    /// invoice has never been created or has already been released/refunded).
    ///
    /// # Arguments
    /// * `invoice_id` — The ID of the invoice to query.
    ///
    /// # Returns
    /// The `funded_amount` currently locked in this escrow invoice, or `0`
    /// if the invoice does not exist.
    pub fn get_escrow_balance(env: Env, invoice_id: u64) -> i128 {
        env.storage()
            .persistent()
            .get::<_, EscrowInvoice>(&invoice_key(invoice_id))
            .map(|inv| inv.funded_amount)
            .unwrap_or(0)
    }

    /// Return the amount a specific payer has deposited toward an invoice.
    ///
    /// # Semantics
    ///
    /// This getter reports the payer's **recorded contribution** for the
    /// invoice, which is historical rather than a live outstanding balance:
    ///
    /// * **Active / Pending** — the total amount the payer has contributed so
    ///   far (their outstanding deposit).
    /// * **Released** — the payer's historical contribution is retained, even
    ///   though the funds have already been paid out to the creator. The value
    ///   therefore does *not* represent funds still held in escrow.
    /// * **Refunded** — the payer's deposit key is removed by
    ///   [`Self::refund`], so this returns `0` once the payer has been
    ///   refunded. Payers not yet refunded in a partially refunded invoice
    ///   still report their recorded contribution.
    ///
    /// Use [`Self::get_escrow_balance`] to read the funds currently locked in
    /// escrow for the invoice.
    pub fn get_deposit(env: Env, invoice_id: u64, payer: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&deposit_key(invoice_id, &payer))
            .unwrap_or(0)
    }

    /// Return the blacklist entry for a payer, if any.
    pub fn get_blacklist_entry(env: Env, payer: Address) -> Option<BlacklistEntry> {
        env.storage().persistent().get(&blacklist_key(&payer))
    }

    /// Return `true` if the payer is blacklisted with a finalised and upheld entry.
    ///
    /// Retired entries no longer count as an active ban.
    pub fn is_payer_blacklisted(env: Env, payer: Address) -> bool {
        env.storage()
            .persistent()
            .get::<_, BlacklistEntry>(&blacklist_key(&payer))
            .map_or(false, |entry| entry.finalised && entry.upheld && !entry.retired)
    }

    /// Return the effective last ledger on which an appeal is accepted.
    ///
    /// The returned value is `ban_ledger + APPEAL_WINDOW_LEDGERS`. An appeal
    /// submitted at exactly this ledger is accepted; one submitted at
    /// `returned + 1` is rejected with [`Error::AppealWindowExpired`]. This
    /// matches the comparison performed by [`Self::submit_appeal`].
    ///
    /// # Errors
    /// * [`Error::NotBlacklisted`] if the payer has no blacklist entry.
    pub fn get_appeal_deadline(env: Env, payer: Address) -> Result<u32, Error> {
        let entry: BlacklistEntry = env
            .storage()
            .persistent()
            .get(&blacklist_key(&payer))
            .ok_or(Error::NotBlacklisted)?;
        Ok(entry.ban_ledger.saturating_add(APPEAL_WINDOW_LEDGERS))
    }
}
