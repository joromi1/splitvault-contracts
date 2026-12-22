//! Shared fixtures for the `split` contract fuzz targets.
//!
//! Each fuzz target builds a fresh [`soroban_sdk::Env`] + registered contract
//! + funded token per input (cheap, in-memory host simulation) and drives one
//! or more contract calls through it.  All contract calls use the `try_*`
//! client variants, which return `Result` instead of panicking.  This avoids
//! any interaction with `std::panic::catch_unwind` or panic hooks, which are
//! incompatible with the soroban host's own internal panic-to-HostError
//! escalation path.
//!
//! Issue #279: [`setup`] returns an *initialized* baseline — it registers the
//! contract and asset and then calls `initialize`, which stamps the schema
//! version. Without that, every lifecycle entry point trips
//! `MigrationRequired` (via `require_schema_current`) and the fuzz run spends
//! itself exercising setup errors instead of protocol logic. Targets that
//! need a custom configuration use [`setup_raw`] and call `initialize`
//! themselves.

use soroban_sdk::testutils::Address as _;
use soroban_sdk::token::StellarAssetClient;
use soroban_sdk::{Address, Env, Vec};
use split::types::{InvoiceOptions, InvoiceOptions2, OverflowBehavior};
use split::{SplitContract, SplitContractClient};

/// Balance minted to every generated payer. Set to `i128::MAX` so that a
/// fuzzed payment `amount` is never rejected by the underlying token
/// contract for insufficient balance — that would just be noise unrelated
/// to the `split` contract logic under test.
pub const PAYER_BALANCE: i128 = i128::MAX;

/// Register a fresh `SplitContract` plus a funded Stellar asset token in a
/// brand-new [`Env`] **and initialize the Split instance**, mirroring
/// `split::test::setup()` followed by `split::test::init_contract()`.
///
/// Issue #279: the shared fixture previously only registered the contract and
/// asset, leaving the Split instance uninitialized. Every lifecycle entry
/// point calls `migrations::require_schema_current`, so an uninitialized
/// fixture made each fuzz run trip `MigrationRequired` before exercising any
/// real logic. This baseline initializes with zero fees and a generated
/// admin/treasury so lifecycle fuzz targets drive the protocol, not setup.
///
/// Use [`setup_raw`] instead when a target must initialize with custom
/// parameters (e.g. a randomized platform fee).
pub fn setup(env: &Env) -> (Address, Address) {
    let (contract_id, token_id) = setup_raw(env);
    init_contract(env, &contract_id, &token_id);
    (contract_id, token_id)
}

/// Register a fresh `SplitContract` plus a funded Stellar asset token in a
/// brand-new [`Env`] **without** initializing the Split instance. Use this only
/// when a fuzz target must call `initialize` with custom parameters; otherwise
/// prefer [`setup`], which returns an initialized baseline.
pub fn setup_raw(env: &Env) -> (Address, Address) {
    env.mock_all_auths();
    let contract_id = env.register(SplitContract, ());
    let token_admin = Address::generate(env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin.clone())
        .address();
    StellarAssetClient::new(env, &token_id).mint(&token_admin, &PAYER_BALANCE);
    (contract_id, token_id)
}

/// Initialize a registered Split contract with a zero-fee, default baseline,
/// mirroring `split::test::init_contract`. `initialize` stamps the schema
/// version, so lifecycle entry points stop tripping `MigrationRequired`.
pub fn init_contract(env: &Env, contract_id: &Address, token_id: &Address) {
    let c = client(env, contract_id);
    let admin = Address::generate(env);
    let treasury = Address::generate(env);
    c.initialize(
        &admin, &0_i128, &treasury, token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
}

pub fn client<'a>(env: &'a Env, contract_id: &Address) -> SplitContractClient<'a> {
    SplitContractClient::new(env, contract_id)
}

/// Fund `who` with [`PAYER_BALANCE`] units of `token_id`.
pub fn fund(env: &Env, token_id: &Address, who: &Address) {
    StellarAssetClient::new(env, token_id).mint(who, &PAYER_BALANCE);
}

/// All-default `InvoiceOptions`. Fuzz targets clone this and override only
/// the fields they are exercising.
pub fn default_options(env: &Env) -> InvoiceOptions {
    InvoiceOptions {
        co_creators: Vec::new(env),
        allow_early_withdrawal: false,
        bonus_pool: 0,
        bonus_max_payers: 0,
        creator_cosigner: None,
        velocity_limit: 0,
        velocity_window: 0,
        prerequisite_id: None,
        tranches: Vec::new(env),
        co_signers: Vec::new(env),
        required_signatures: 0,
        penalty_bps: None,
        penalty_deadline: None,
        min_funding_bps: None,
        release_stages: Vec::new(env),
        price_oracle: None,
        swap_tokens: Vec::new(env),
        tax_bps: None,
        tax_authority: None,
        insurance_premium_bps: None,
        smart_route: None,
        notification_contract: None,
        overflow_behavior: OverflowBehavior::Reject,
        convert_to_stream: false,
        accepted_tokens: Vec::new(env),
        forward_to: None,
        forward_invoice_id: None,
        split_rules: Vec::new(env),
        auto_resolve_rules: Vec::new(env),
        condition_oracle: None,
        cross_chain_ref: None,
        allowed_payers: None,
        priorities: Vec::new(env),
        refund_grace_secs: None,
        scheduled_release_at: None,
        require_kyc: false,
        ratios: Vec::new(env),
        cosigners: None,
        cosigner_threshold: None,
        // Issue #280: delegate InvoiceOptions2 defaults to its own Default impl so
        // this fixture stays in sync automatically as the type evolves.
        ext: InvoiceOptions2::default(),
    }
}

/// Compute a `u64` ledger timestamp `offset_secs` away from `now`, clamped
/// to `[0, u64::MAX]` — lets fuzzed signed offsets probe both past and future
/// deadlines without ever constructing a nonsensical wrapped-around timestamp.
pub fn offset_timestamp(now: u64, offset_secs: i64) -> u64 {
    let wide = now as i128 + offset_secs as i128;
    wide.clamp(0, u64::MAX as i128) as u64
}

/// Issue #286: Shared fuzz input for `fuzz_pay` so checked-in corpus seeds can
/// be replayed deterministically in CI reachability tests.
#[derive(Debug, arbitrary::Arbitrary)]
pub struct PayFuzzInput {
    pub deadline_offset_secs: i32,
    pub invoice_id: u64,
    pub amount: i128,
    pub nonce: u64,
    pub auto_convert: bool,
    pub donate_on_failure: bool,
    pub reuse_creator_as_payer: bool,
}

/// Outcome flags returned by [`run_pay_case`] for reachability verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayOutcome {
    pub invoice_created: bool,
    pub payment_succeeded: bool,
}

/// Execute one `fuzz_pay` scenario against a fresh initialized Soroban host.
pub fn run_pay_case(input: &PayFuzzInput) -> PayOutcome {
    let env = Env::default();
    let (contract_id, token_id) = setup(&env);
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient);
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let now = env.ledger().timestamp();
    let deadline = offset_timestamp(now, input.deadline_offset_secs as i64);
    let options = default_options(&env);

    let seed_id = c
        .try_create_invoice(&creator, &recipients, &amounts, &token_id, &deadline, &options)
        .ok()
        .and_then(|r| r.ok());

    let payer = if input.reuse_creator_as_payer {
        creator.clone()
    } else {
        Address::generate(&env)
    };
    fund(&env, &token_id, &payer);

    let invoice_id = match seed_id {
        Some(id) if input.invoice_id % 2 == 0 => id,
        _ => input.invoice_id,
    };

    let pay_res = c.try_pay(
        &payer,
        &invoice_id,
        &input.amount,
        &input.nonce,
        &input.auto_convert,
        &input.donate_on_failure,
        &None,
    );

    PayOutcome {
        invoice_created: seed_id.is_some(),
        payment_succeeded: matches!(pay_res, Ok(Ok(()))),
    }
}

/// Issue #286: Shared fuzz input for `fuzz_release` so checked-in corpus seeds
/// can be replayed deterministically in CI reachability tests.
#[derive(Debug, arbitrary::Arbitrary)]
pub struct ReleaseFuzzInput {
    pub deadline_offset_secs: i32,
    pub pay_amount: i64,
    pub advance_past_deadline: bool,
    pub invoice_id: u64,
    pub call_twice: bool,
}

/// Outcome flags returned by [`run_release_case`] for reachability verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseOutcome {
    pub invoice_created: bool,
    pub released: bool,
}

/// Execute one `fuzz_release` scenario against a fresh initialized Soroban host.
pub fn run_release_case(input: &ReleaseFuzzInput) -> ReleaseOutcome {
    use soroban_sdk::testutils::Ledger as _;
    use split::types::InvoiceStatus;

    let env = Env::default();
    let (contract_id, token_id) = setup(&env);
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient);
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let now = env.ledger().timestamp();
    let deadline = offset_timestamp(now, input.deadline_offset_secs as i64);
    let options = default_options(&env);

    let seed_id = c
        .try_create_invoice(&creator, &recipients, &amounts, &token_id, &deadline, &options)
        .ok()
        .and_then(|r| r.ok());

    if let Some(id) = seed_id {
        if input.pay_amount > 0 {
            let payer = Address::generate(&env);
            fund(&env, &token_id, &payer);
            let _ = c.try_pay(
                &payer,
                &id,
                &(input.pay_amount as i128),
                &0u64,
                &false,
                &false,
                &None,
            );
        }
    }

    if input.advance_past_deadline {
        env.ledger().set_timestamp(deadline.saturating_add(1));
    }

    let invoice_id = match seed_id {
        Some(id) if input.invoice_id % 2 == 0 => id,
        _ => input.invoice_id,
    };

    let _ = c.try_release(&invoice_id);
    if input.call_twice {
        let _ = c.try_release(&invoice_id);
    }

    let released = seed_id
        .map(|id| c.get_invoice(&id).status == InvoiceStatus::Released)
        .unwrap_or(false);

    ReleaseOutcome {
        invoice_created: seed_id.is_some(),
        released,
    }
}

#[cfg(test)]
mod reachability_tests {
    use super::*;
    use arbitrary::{Arbitrary, Unstructured};

    #[test]
    fn checked_in_pay_seed_reaches_successful_payment() {
        let raw = include_bytes!("../corpus/fuzz_pay/seed_valid_lifecycle");
        let mut u = Unstructured::new(raw);
        let input = PayFuzzInput::arbitrary(&mut u).expect("valid pay seed");
        let outcome = run_pay_case(&input);
        assert!(outcome.invoice_created, "pay seed must create invoice");
        assert!(outcome.payment_succeeded, "pay seed must succeed in pay()");
    }

    #[test]
    fn checked_in_release_seed_reaches_released_state() {
        let raw = include_bytes!("../corpus/fuzz_release/seed_valid_lifecycle");
        let mut u = Unstructured::new(raw);
        let input = ReleaseFuzzInput::arbitrary(&mut u).expect("valid release seed");
        let outcome = run_release_case(&input);
        assert!(outcome.invoice_created, "release seed must create invoice");
        assert!(outcome.released, "release seed must reach Released status");
    }
}

#[cfg(test)]
mod pay_accounting_tests {
    use super::*;
    use soroban_sdk::token::Client as TokenClient;

    #[test]
    fn failed_payment_leaves_accounting_unchanged_and_valid_payment_succeeds() {
        let env = Env::default();
        let (contract_id, token_id) = setup(&env);
        let c = client(&env, &contract_id);
        let tk = TokenClient::new(&env, &token_id);

        let creator = Address::generate(&env);
        let recipient = Address::generate(&env);
        let payer = Address::generate(&env);
        fund(&env, &token_id, &payer);

        let mut recipients = Vec::new(&env);
        recipients.push_back(recipient);
        let mut amounts = Vec::new(&env);
        amounts.push_back(1_000_i128);
        let deadline = offset_timestamp(env.ledger().timestamp(), 1_000);
        let id = c.create_invoice(
            &creator,
            &recipients,
            &amounts,
            &token_id,
            &deadline,
            &default_options(&env),
        );

        let funded_b = c.get_invoice(&id).funded;
        let dep_b = c.get_deposit(&id, &payer);
        let payer_b = tk.balance(&payer);
        let contract_b = tk.balance(&contract_id);

        // Deterministic invalid amount (0) must fail and leave accounting untouched.
        let bad = c.try_pay(&payer, &id, &0_i128, &0_u64, &false, &false, &None);
        assert!(!matches!(bad, Ok(Ok(()))));
        assert_eq!(c.get_invoice(&id).funded, funded_b);
        assert_eq!(c.get_deposit(&id, &payer), dep_b);
        assert_eq!(tk.balance(&payer), payer_b);
        assert_eq!(tk.balance(&contract_id), contract_b);

        // Valid payment reaches acceptance and updates accounting.
        let ok = c.try_pay(&payer, &id, &400_i128, &0_u64, &false, &false, &None);
        assert!(matches!(ok, Ok(Ok(()))));
        assert_eq!(c.get_invoice(&id).funded, 400);
        assert_eq!(c.get_deposit(&id, &payer), 400);
    }
}
    }
}
