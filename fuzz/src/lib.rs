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
use soroban_sdk::token::{StellarAssetClient, TokenClient};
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
    fund_with(env, token_id, who, PAYER_BALANCE);
}

/// Fund `who` with an explicit `amount` of `token_id`.
///
/// Issue #399: lets boundary tests create a precise payer balance (e.g. equal
/// to the requested payment, or one unit less) without bypassing the shared
/// fixture. [`fund`] remains the convenient `i128::MAX` default for harnesses
/// that intentionally exclude token-balance failures.
pub fn fund_with(env: &Env, token_id: &Address, who: &Address, amount: i128) {
    StellarAssetClient::new(env, token_id).mint(who, &amount);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fund_with_creates_exact_payer_balance() {
        let env = Env::default();
        let (_, token_id) = setup(&env);
        let payer = Address::generate(&env);
        let requested = 1_000_i128;

        fund_with(&env, &token_id, &payer, requested);
        assert_eq!(TokenClient::new(&env, &token_id).balance(&payer), requested);

        let short_payer = Address::generate(&env);
        fund_with(&env, &token_id, &short_payer, requested - 1);
        assert_eq!(
            TokenClient::new(&env, &token_id).balance(&short_payer),
            requested - 1
        );
    }

    #[test]
    fn fund_defaults_to_payer_balance() {
        let env = Env::default();
        let (_, token_id) = setup(&env);
        let payer = Address::generate(&env);

        fund(&env, &token_id, &payer);
        assert_eq!(
            TokenClient::new(&env, &token_id).balance(&payer),
            PAYER_BALANCE
        );
    }
}

mod create_invoice_bps_tests {
    use super::*;

    #[test]
    fn create_invoice_exercises_bps_boundary_9999_10000_and_10001() {
        let env = Env::default();
        let (contract_id, token_id) = setup(&env);
        let c = client(&env, &contract_id);

        let creator = Address::generate(&env);
        let deadline = offset_timestamp(env.ledger().timestamp(), 1_000);
        let opts = default_options(&env);

        // Mismatched lengths: 2 recipients, 1 amount -> rejected.
        let mut recs = Vec::new(&env);
        recs.push_back(Address::generate(&env));
        recs.push_back(Address::generate(&env));
        let mut amts = Vec::new(&env);
        amts.push_back(500_i128);
        assert!(c
            .try_create_invoice(&creator, &recs, &amts, &token_id, &deadline, &opts)
            .is_err());

        // Matching lengths: 2 recipients, 2 positive amounts -> accepted.
        amts.push_back(500_i128);
        let ok = c.try_create_invoice(&creator, &recs, &amts, &token_id, &deadline, &opts);
        assert!(matches!(ok, Ok(Ok(_))));

        // BPS boundary coverage: 9_999 and 10_000 accepted, 10_001 rejected.
        let mut bps_recs = Vec::new(&env);
        bps_recs.push_back(Address::generate(&env));
        let mut bps_amts = Vec::new(&env);
        bps_amts.push_back(1_000_i128);

        for valid_bps in [9_999_u32, 10_000_u32] {
            let mut bps_opts = default_options(&env);
            bps_opts.min_funding_bps = Some(valid_bps);
            bps_opts.penalty_bps = Some(valid_bps);
            bps_opts.insurance_premium_bps = Some(valid_bps);
            bps_opts.tax_bps = Some(valid_bps);
            bps_opts.tax_authority = Some(Address::generate(&env));
            let res = c.try_create_invoice(
                &creator,
                &bps_recs,
                &bps_amts,
                &token_id,
                &deadline,
                &bps_opts,
            );
            assert!(
                matches!(res, Ok(Ok(_))),
                "bps {} should be accepted at creation",
                valid_bps
            );
        }

        // Out-of-range 10_001 must reach rejection without harness clamping.
        let mut invalid_opts = default_options(&env);
        invalid_opts.penalty_bps = Some(10_001_u32);
        let rejected = c.try_create_invoice(
            &creator,
            &bps_recs,
            &bps_amts,
            &token_id,
            &deadline,
            &invalid_opts,
        );
        assert!(rejected.is_err(), "bps 10_001 must be rejected at creation");
    }

    #[test]
    fn pay_rejects_invalid_amount_and_preserves_accounting() {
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
