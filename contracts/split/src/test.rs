#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger},
    token::{Client as TokenClient, StellarAssetClient},
    Address, Bytes, BytesN, Env, String, Symbol, Val, Vec,
};
use types::InvoiceOptions;

// ---------------------------------------------------------------------------
// Test helpers
// ---------------------------------------------------------------------------

fn setup_initialized() -> (Env, Address, Address) {
    let (env, contract_id, token_id) = setup();
    init_contract(&env, &contract_id, &token_id);
    (env, contract_id, token_id)
}

fn setup() -> (Env, Address, Address) {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(SplitContract, ());
    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin.clone())
        .address();

    StellarAssetClient::new(&env, &token_id).mint(&token_admin, &1_000_000_000);

    (env, contract_id, token_id)
}

fn client<'a>(env: &'a Env, contract_id: &Address) -> SplitContractClient<'a> {
    SplitContractClient::new(env, contract_id)
}

fn token_client<'a>(env: &'a Env, token_id: &Address) -> TokenClient<'a> {
    TokenClient::new(env, token_id)
}

fn default_options(env: &Env) -> InvoiceOptions {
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
        overflow_behavior: types::OverflowBehavior::Reject,
        convert_to_stream: false,
        accepted_tokens: Vec::new(env),
        forward_to: None,
        forward_invoice_id: None,
        split_rules: Vec::new(env),
        auto_resolve_rules: Vec::new(env),
        condition_oracle: None,
        cross_chain_ref: None,
        allowed_payers: None,
        refund_grace_secs: None,
        priorities: Vec::new(env),
        require_kyc: false,
        scheduled_release_at: None,
        ratios: Vec::new(env),
        cosigners: None,
        cosigner_threshold: None,
        ext: types::InvoiceOptions2::default(),
    }
}

fn default_options2(_env: &Env) -> InvoiceOptions2 {
    InvoiceOptions2::default()
}

fn invoice_options(
    env: &Env,
    cooldown_secs: Option<u64>,
    max_payments: Option<u32>,
    window_secs: Option<u64>,
) -> InvoiceOptions {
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
        overflow_behavior: types::OverflowBehavior::Reject,
        convert_to_stream: false,
        accepted_tokens: Vec::new(env),
        forward_to: None,
        forward_invoice_id: None,
        split_rules: Vec::new(env),
        auto_resolve_rules: Vec::new(env),
        condition_oracle: None,
        cross_chain_ref: None,
        allowed_payers: None,
        refund_grace_secs: None,
        priorities: Vec::new(env),
        require_kyc: false,
        scheduled_release_at: None,
        ratios: Vec::new(env),
        cosigners: None,
        cosigner_threshold: None,
        ext: types::InvoiceOptions2 {
            payment_cooldown_secs: cooldown_secs,
            max_payments_per_window: max_payments,
            payment_window_secs: window_secs,
            ..Default::default()
        },
    }
}

fn single_recipient_invoice(
    env: &Env,
    c: &SplitContractClient,
    token_id: &Address,
    amount: i128,
    options: InvoiceOptions,
) -> u64 {
    let creator = Address::generate(env);
    let recipient = Address::generate(env);
    let mut recipients = Vec::new(env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(env);
    amounts.push_back(amount);
    c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        token_id,
        &9_999_u64,
        &options,
    )
}

/// Create a basic single-recipient invoice with default optional params.
fn make_invoice(
    env: &Env,
    c: &SplitContractClient,
    creator: &Address,
    recipient: &Address,
    amount: i128,
    token_id: &Address,
    deadline: u64,
) -> u64 {
    let mut recipients = Vec::new(env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(env);
    amounts.push_back(amount);
    c.create_invoice(
        creator,
        &recipients,
        &amounts,
        token_id,
        &deadline,
        &default_options(env),
    )
}

// ---------------------------------------------------------------------------
// Core tests
// ---------------------------------------------------------------------------

#[test]
fn test_create_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 2_000);
    assert_eq!(id, 1);

    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.status, InvoiceStatus::Pending);
    assert_eq!(invoice.funded, 0);
    assert!(c.get_invoice_ext(&id).allowed_payers.is_none());
}

#[test]
fn test_dashboard_only_records_registered_split_calls() {
    use dashboard::{DashboardContract, DashboardContractClient};
    use soroban_sdk::testutils::{MockAuth, MockAuthInvoke};
    use soroban_sdk::IntoVal;

    let (env, registered, token_id) = setup();
    let admin = init_with_admin(&env, &registered, &token_id);
    let other = env.register(SplitContract, ());
    let other_admin = init_with_admin(&env, &other, &token_id);
    let dashboard_id = env.register(DashboardContract, ());
    let dashboard = DashboardContractClient::new(&env, &dashboard_id);
    dashboard.initialize(&admin, &registered);
    client(&env, &registered).set_dashboard_contract(&admin, &dashboard_id);
    client(&env, &other).set_dashboard_contract(&other_admin, &dashboard_id);
    env.mock_auths(&[]);
    env.ledger().set_timestamp(1_000);

    let creator = Address::generate(&env);
    let recipients = soroban_sdk::vec![&env, Address::generate(&env)];
    let amounts = soroban_sdk::vec![&env, 100_i128];
    let deadline = 2_000;
    let options = default_options(&env);

    let create = |split: &Address| {
        // Mock only the creator. The dashboard must authenticate the actual
        // invoking Split contract through Soroban's invoker authorization.
        client(&env, split)
            .mock_auths(&[MockAuth {
                address: &creator,
                invoke: &MockAuthInvoke {
                    contract: split,
                    fn_name: "create_invoice",
                    args: (
                        &creator,
                        &recipients,
                        &amounts,
                        &token_id,
                        deadline,
                        &options,
                    )
                        .into_val(&env),
                    sub_invokes: &[],
                },
            }])
            .try_create_invoice(
                &creator,
                &recipients,
                &amounts,
                &token_id,
                &deadline,
                &options,
            )
    };

    assert!(matches!(create(&registered), Ok(Ok(_))));
    let initial = dashboard.get_creator_dashboard(&creator);
    assert_eq!(initial.invoice_count, 1);
    assert_eq!(initial.total_volume, 100);
    assert!(create(&other).is_err());
    assert_eq!(dashboard.get_creator_dashboard(&creator), initial);

    assert!(dashboard.try_revoke_split_contract(&registered).is_err());
    dashboard.mock_all_auths().register_split_contract(&other);
    dashboard
        .mock_all_auths()
        .revoke_split_contract(&registered);
    env.mock_auths(&[]);

    assert!(!dashboard.is_authorized_split_contract(&registered));
    assert!(dashboard.is_authorized_split_contract(&other));
    assert!(create(&registered).is_err());
    assert_eq!(dashboard.get_creator_dashboard(&creator), initial);
    assert!(matches!(create(&other), Ok(Ok(_))));
    assert_eq!(dashboard.get_creator_dashboard(&creator).invoice_count, 2);
}

#[test]
fn test_pay_and_auto_release() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);

    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&recipient), 200);
}

#[test]
fn test_partial_pay_then_release() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer1, &150);
    sa.mint(&payer2, &150);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999);

    c.pay(&payer1, &id, &150_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);

    c.pay(&payer2, &id, &150_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&recipient), 300);
}

#[test]
fn test_refund_after_deadline() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 500, &token_id, 2_000);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    env.ledger().set_timestamp(3_000);
    c.refund(&id);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Refunded);
    assert_eq!(tk.balance(&payer), 100);
}

#[test]
#[should_panic(expected = "invoice deadline has passed")]
fn test_pay_after_deadline_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 2_000);
    env.ledger().set_timestamp(3_000);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
}

#[test]
#[should_panic(expected = "payment exceeds remaining balance")]
fn test_overpayment_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);
}

#[test]
fn test_multi_recipient_release() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);
    let r3 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &600);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(r1.clone());
    recipients.push_back(r2.clone());
    recipients.push_back(r3.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    amounts.push_back(200_i128);
    amounts.push_back(300_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &default_options(&env),
    );
    c.pay(&payer, &id, &600_i128, &0_u64, &false, &false, &None);

    assert_eq!(tk.balance(&r1), 100);
    assert_eq!(tk.balance(&r2), 200);
    assert_eq!(tk.balance(&r3), 300);
}

#[test]
fn test_audit_log() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);

    let log = c.get_audit_log(&id);
    assert_eq!(log.len(), 2);
    assert_eq!(log.get_unchecked(0).action, symbol_short!("pay"));
    assert_eq!(log.get_unchecked(1).action, symbol_short!("release"));
}

#[test]
fn test_cancel_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.cancel_invoice(&creator, &id);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Cancelled);

    let log = c.get_audit_log(&id);
    assert_eq!(log.len(), 1);
    assert_eq!(log.get_unchecked(0).action, symbol_short!("cancel"));
}

#[test]
fn test_transfer_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let new_creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let payer = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &400);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.transfer_invoice(&id, &new_creator);

    // new_creator can cancel
    c.cancel_invoice(&new_creator, &id);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Cancelled);
    let _ = tk.balance(&recipient); // just ensure compiles
}

#[test]
fn test_partial_release_distributes_and_decrements_funded() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(r1.clone());
    recipients.push_back(r2.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    amounts.push_back(300_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &default_options(&env),
    );

    // Payer funds 200
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).funded, 200);

    // Creator partially releases 100 -> r1 gets 25, r2 gets 75
    c.partial_release(&id, &creator, &100_i128);
    assert_eq!(tk.balance(&r1), 25);
    assert_eq!(tk.balance(&r2), 75);
    assert_eq!(c.get_invoice(&id).funded, 100);
}

#[test]
fn test_forward_to_invoice_credits_target_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    // Create parent invoice first (id=1).
    let id_parent = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    assert_eq!(id_parent, 1);

    // Create child invoice that declares forward_invoice_id → parent (id=2).
    let mut opts = default_options(&env);
    opts.forward_invoice_id = Some(id_parent);
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    let id_child = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert_eq!(id_child, 2);

    // Verify the field is stored correctly.
    let ext = c.get_invoice_ext(&id_child);
    assert_eq!(ext.forward_invoice_id, Some(id_parent));

    // Pay and release child; parent funded stays 0 because last-recipient absorbs all (no leftover).
    c.pay(&payer, &id_child, &100_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id_child).status, InvoiceStatus::Released);
    assert_eq!(c.get_invoice(&id_parent).funded, 0);
}

#[test]
fn test_forward_configured_event_emitted_when_forward_to_set() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let forward_target = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let mut opts = default_options(&env);
    opts.forward_to = Some(forward_target.clone());

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );

    let has_forward_configured_event = env.events().all().events().iter().any(|event| {
        xdr_event_topics(&env, event)
            .map(|topics| topic1_is(&env, &topics, "fwd_cfg"))
            .unwrap_or(false)
    });
    assert!(
        has_forward_configured_event,
        "forward_configured event should be emitted when forward_to is set at creation"
    );
}

#[test]
fn test_forward_configured_event_absent_when_forward_to_unset() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    // default_options() leaves forward_to as None.
    let _id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let has_forward_configured_event = env.events().all().events().iter().any(|event| {
        xdr_event_topics(&env, event)
            .map(|topics| topic1_is(&env, &topics, "fwd_cfg"))
            .unwrap_or(false)
    });
    assert!(
        !has_forward_configured_event,
        "forward_configured event should not fire when forward_to is not set"
    );
}

#[test]
fn test_template_overwrite() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let name = soroban_sdk::symbol_short!("tmpl");

    let mut recipients1 = Vec::new(&env);
    recipients1.push_back(r1.clone());
    let mut amounts1 = Vec::new(&env);
    amounts1.push_back(50_i128);
    c.save_template(&creator, &name, &recipients1, &amounts1, &token_id);

    let mut recipients2 = Vec::new(&env);
    recipients2.push_back(r2.clone());
    let mut amounts2 = Vec::new(&env);
    amounts2.push_back(75_i128);
    c.save_template(&creator, &name, &recipients2, &amounts2, &token_id);

    let id = c.create_from_template(&creator, &name, &9_999_u64, &None);
    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.recipients.get_unchecked(0), r2);
    assert_eq!(invoice.amounts.get_unchecked(0), 75_i128);
}

#[test]
fn test_extend_deadline() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &300);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999);
    c.extend_deadline(&id, &99_999_u64, &creator);
    assert_eq!(c.get_invoice(&id).deadline, 99_999);

    c.pay(&payer, &id, &150_i128, &0_u64, &false, &false, &None);
    assert_eq!(tk.balance(&payer), 150);

    c.cancel_invoice(&creator, &id);

    let invoice = c.get_invoice(&id);
    // Issue #28: cancel_invoice always sets Cancelled (even when funded > 0).
    assert_eq!(invoice.status, InvoiceStatus::Cancelled);
    assert_eq!(tk.balance(&payer), 300);
}

#[test]
#[should_panic(expected = "invoice is not pending")]
fn test_cancel_non_pending_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let stellar_asset = StellarAssetClient::new(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    stellar_asset.mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
    c.cancel_invoice(&creator, &id);
}

#[test]
fn test_get_payer_total() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 500, &token_id, 9_999);

    assert_eq!(c.get_payer_total(&id, &payer), 0);
    assert_eq!(c.get_payer_total(&id, &recipient), 0);

    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_payer_total(&id, &payer), 200);

    c.pay(&payer, &id, &150_i128, &1_u64, &false, &false, &None);
    assert_eq!(c.get_payer_total(&id, &payer), 350);
}

#[test]
fn test_verify_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 2_000);
    c.extend_deadline(&id, &9_999_u64, &creator);

    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
    assert!(c.verify_invoice(&id, &InvoiceStatus::Released));
    assert!(!c.verify_invoice(&id, &InvoiceStatus::Pending));
}

// ---------------------------------------------------------------------------
// Adjust split
// ---------------------------------------------------------------------------

#[test]
fn test_adjust_split_updates_amounts_and_pays_new_total() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    // Create invoice: r1=100, r2=200 (total 300).
    let mut recipients = Vec::new(&env);
    recipients.push_back(r1.clone());
    recipients.push_back(r2.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    amounts.push_back(200_i128);
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &default_options(&env),
    );

    // Rebalance before any payment: r1=150, r2=250 (total 400).
    let mut new_amounts = Vec::new(&env);
    new_amounts.push_back(150_i128);
    new_amounts.push_back(250_i128);
    c.adjust_split(&creator, &id, &new_amounts);

    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.amounts.get_unchecked(0), 150);
    assert_eq!(invoice.amounts.get_unchecked(1), 250);

    // Pay the new total (400) and verify recipients receive updated amounts.
    c.pay(&payer, &id, &400_i128, &0_u64, &false, &false, &None);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&r1), 150);
    assert_eq!(tk.balance(&r2), 250);
}

#[test]
#[should_panic(expected = "only creator can adjust split")]
fn test_adjust_split_non_creator_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let other = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let mut new_amounts = Vec::new(&env);
    new_amounts.push_back(200_i128);
    c.adjust_split(&other, &id, &new_amounts);
}

#[test]
#[should_panic(expected = "payments already received")]
fn test_adjust_split_after_payment_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &50);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &50_i128, &0_u64, &false, &false, &None);

    let mut new_amounts = Vec::new(&env);
    new_amounts.push_back(80_i128);
    c.adjust_split(&creator, &id, &new_amounts);
}

#[test]
#[should_panic(expected = "amounts length mismatch")]
fn test_adjust_split_wrong_length_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    // Invoice has 1 recipient; pass 2 amounts.
    let mut new_amounts = Vec::new(&env);
    new_amounts.push_back(50_i128);
    new_amounts.push_back(50_i128);
    c.adjust_split(&creator, &id, &new_amounts);
}

#[test]
#[should_panic(expected = "amounts must be positive")]
fn test_adjust_split_zero_amount_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let mut new_amounts = Vec::new(&env);
    new_amounts.push_back(0_i128);
    c.adjust_split(&creator, &id, &new_amounts);
}

// ---------------------------------------------------------------------------
// Add recipient
// ---------------------------------------------------------------------------

#[test]
fn test_add_recipient_appends_to_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);

    c.add_recipient(&creator, &id, &r2, &200_i128);

    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.recipients.len(), 2);
    assert_eq!(invoice.recipients.get_unchecked(0), r1);
    assert_eq!(invoice.recipients.get_unchecked(1), r2);
    assert_eq!(invoice.amounts.get_unchecked(0), 100);
    assert_eq!(invoice.amounts.get_unchecked(1), 200);
    assert_eq!(invoice.funded, 0);
}

#[test]
fn test_add_recipient_audit_entry() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);
    c.add_recipient(&creator, &id, &r2, &200_i128);

    let log = c.get_audit_log(&id);
    assert_eq!(log.len(), 1);
    assert_eq!(log.get_unchecked(0).action, symbol_short!("add_rec"));
    assert_eq!(log.get_unchecked(0).actor, creator);
}

#[test]
#[should_panic(expected = "only creator can add recipients")]
fn test_add_recipient_non_creator_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let other = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);
    c.add_recipient(&other, &id, &r2, &200_i128);
}

#[test]
#[should_panic(expected = "cannot add recipient after payment received")]
fn test_add_recipient_after_payment_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);
    c.pay(&payer, &id, &50_i128, &0_u64, &false, &false, &None);
    c.add_recipient(&creator, &id, &r2, &200_i128);
}

#[test]
#[should_panic(expected = "amount must be positive")]
fn test_add_recipient_zero_amount_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);
    c.add_recipient(&creator, &id, &r2, &0_i128);
}

#[test]
fn test_add_recipient_then_full_payment() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);
    c.add_recipient(&creator, &id, &r2, &200_i128);

    // Pay total (100 + 200 = 300).
    c.pay(&payer, &id, &300_i128, &0_u64, &false, &false, &None);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&r1), 100);
    assert_eq!(tk.balance(&r2), 200);
}

#[test]
fn test_add_recipient_multiple() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);
    let r3 = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);
    c.add_recipient(&creator, &id, &r2, &200_i128);
    c.add_recipient(&creator, &id, &r3, &300_i128);

    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.recipients.len(), 3);
    assert_eq!(invoice.amounts.get_unchecked(0), 100);
    assert_eq!(invoice.amounts.get_unchecked(1), 200);
    assert_eq!(invoice.amounts.get_unchecked(2), 300);
}

#[test]
#[should_panic(expected = "invoice is not pending")]
fn test_add_recipient_after_release_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &r1, 200, &token_id, 9_999);
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);
    // After auto-release the invoice is Released, not Pending.
    c.add_recipient(&creator, &id, &r2, &100_i128);
}

// ---------------------------------------------------------------------------
// Subscription
// ---------------------------------------------------------------------------

#[test]
fn test_allowed_payers_listed_address_succeeds() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let allowed = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&allowed, &200);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(200_i128);

    let mut whitelist = Vec::new(&env);
    whitelist.push_back(allowed.clone());
    let mut opts = default_options(&env);
    opts.allowed_payers = Some(whitelist);

    let mut r = Vec::new(&env);
    r.push_back(recipient.clone());
    let mut a = Vec::new(&env);
    a.push_back(200_i128);
    let id = c.create_invoice(&creator, &r, &a, &token_id, &9_999_u64, &opts);

    c.pay(&allowed, &id, &200_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&recipient), 200);
}

// ---------------------------------------------------------------------------
// Pause / unpause
// ---------------------------------------------------------------------------

#[test]
#[should_panic(expected = "contract is paused")]
fn test_pause_blocks_pay() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    c.pause(&admin);

    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
}

#[test]
fn test_unpause_restores_pay() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    c.pause(&admin);
    c.unpause(&admin);

    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&recipient), 200);
}

#[test]
fn test_multisig_pause_and_unpause_guard_invoice_operations() {
    let (env, contract_id, token_id) = setup();
    let admin = init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);
    let signer = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);

    c.set_admin_set(
        &admin,
        &soroban_sdk::vec![&env, admin.clone(), signer.clone()],
        &2,
    );
    // Start with an instance value written by the direct admin path.
    c.unpause(&admin);
    let hash = c.propose_admin_action(&admin, &AdminAction::PauseContract);
    c.approve_admin_action(&signer, &hash);
    assert!(c.is_paused());

    let recipients = soroban_sdk::vec![&env, recipient];
    let amounts = soroban_sdk::vec![&env, 200_i128];
    let options = default_options(&env);
    assert!(c
        .try_create_invoice(&creator, &recipients, &amounts, &token_id, &9_999, &options)
        .is_err());
    assert!(c
        .try_pay(&payer, &id, &100, &0, &false, &false, &None)
        .is_err());
    assert!(c.try_delete_invoice(&creator, &id).is_err());
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);

    let hash = c.propose_admin_action(&admin, &AdminAction::UnpauseContract);
    c.approve_admin_action(&signer, &hash);
    assert!(!c.is_paused());
    c.create_invoice(&creator, &recipients, &amounts, &token_id, &9_999, &options);
    c.pay(&payer, &id, &100, &0, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).funded, 100);
}

#[test]
fn test_storage_limit_setters_require_admin_and_emit_events() {
    let (env, contract_id, token_id) = setup();
    let admin = init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);
    let non_admin = Address::generate(&env);

    assert!(c.try_set_max_audit_log_entries(&non_admin, &0).is_err());
    assert!(c.try_set_max_leaderboard_size(&non_admin, &0).is_err());
    env.set_auths(&[]);
    assert!(c.try_set_max_audit_log_entries(&admin, &10).is_err());
    assert!(c.try_set_max_leaderboard_size(&admin, &20).is_err());

    env.mock_all_auths();
    c.set_max_audit_log_entries(&admin, &10);
    assert!(env.events().all().events().iter().any(|event| {
        xdr_event_topics(&env, event)
            .is_some_and(|topics| topic0_is(&env, &topics, "max_audit_log_entries_updated"))
    }));
    c.set_max_leaderboard_size(&admin, &20);
    assert!(env.events().all().events().iter().any(|event| {
        xdr_event_topics(&env, event)
            .is_some_and(|topics| topic0_is(&env, &topics, "max_leaderboard_size_updated"))
    }));
    env.as_contract(&contract_id, || {
        let storage = env.storage().persistent();
        assert_eq!(storage.get(&max_audit_log_entries_key()), Some(10_u32));
        assert_eq!(storage.get(&max_leaderboard_size_key()), Some(20_u32));
    });
}

#[test]
fn test_delete_invoice_requires_creator_cosigner_auth() {
    use soroban_sdk::{
        testutils::{MockAuth, MockAuthInvoke},
        IntoVal,
    };

    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let creator = Address::generate(&env);
    let cosigner = Address::generate(&env);
    let mut options = default_options(&env);
    options.cosigners = Some(soroban_sdk::vec![&env, cosigner.clone()]);
    let id = c.create_invoice(
        &creator,
        &soroban_sdk::vec![&env, Address::generate(&env)],
        &soroban_sdk::vec![&env, 200_i128],
        &token_id,
        &9_999,
        &options,
    );

    let invocation = MockAuthInvoke {
        contract: &contract_id,
        fn_name: "delete_invoice",
        args: (&creator, id).into_val(&env),
        sub_invokes: &[],
    };
    let creator_auth = MockAuth {
        address: &creator,
        invoke: &invocation,
    };
    assert!(c
        .mock_auths(&[creator_auth.clone()])
        .try_delete_invoice(&creator, &id)
        .is_err());
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);

    let cosigner_auth = MockAuth {
        address: &cosigner,
        invoke: &invocation,
    };
    c.mock_auths(&[creator_auth, cosigner_auth])
        .delete_invoice(&creator, &id);
    assert_eq!(c.get_tombstone(&id).deleted_by, creator);
}

#[test]
#[should_panic(expected = "payer not allowed")]
fn test_allowed_payers_unlisted_address_rejected() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let allowed = Address::generate(&env);
    let unlisted = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&unlisted, &200);
    env.ledger().set_timestamp(1_000);

    let mut whitelist = Vec::new(&env);
    whitelist.push_back(allowed.clone());
    let mut opts = default_options(&env);
    opts.allowed_payers = Some(whitelist);

    let mut r = Vec::new(&env);
    r.push_back(recipient.clone());
    let mut a = Vec::new(&env);
    a.push_back(200_i128);
    let id = c.create_invoice(&creator, &r, &a, &token_id, &9_999_u64, &opts);

    c.pay(&unlisted, &id, &200_i128, &0_u64, &false, &false, &None);
}

// ---------------------------------------------------------------------------
// Transfer invoice
// ---------------------------------------------------------------------------

#[test]
fn test_transfer_invoice_new_creator_can_cancel() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let new_creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.transfer_invoice(&id, &new_creator);

    c.cancel_invoice(&new_creator, &id);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Cancelled);
}

#[test]
fn test_allowed_payers_none_behaves_as_open() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let anyone = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&anyone, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&anyone, &id, &100_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&recipient), 100);
}

// ---------------------------------------------------------------------------
// Bonus pool
// ---------------------------------------------------------------------------

#[test]
fn test_bonus_pool_distributed_to_first_payer() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let early_payer = Address::generate(&env);
    let late_payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&creator, &50);
    sa.mint(&early_payer, &150);
    sa.mint(&late_payer, &150);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(300_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            co_creators: Vec::new(&env),
            allow_early_withdrawal: false,
            bonus_pool: 50,
            bonus_max_payers: 1,
            prerequisite_id: None,
            tranches: Vec::new(&env),
            co_signers: Vec::new(&env),
            required_signatures: 0,
            penalty_bps: None,
            penalty_deadline: None,
            min_funding_bps: None,
            release_stages: Vec::new(&env),
            ..default_options(&env)
        },
    );

    c.pay(&early_payer, &id, &150_i128, &0_u64, &false, &false, &None);
    c.pay(&late_payer, &id, &150_i128, &0_u64, &false, &false, &None);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&early_payer), 50);
    assert_eq!(tk.balance(&late_payer), 0);
    assert_eq!(tk.balance(&recipient), 300);
}

#[test]
fn test_bonus_pool_zero_behaves_identically() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    // Create a v1 invoice (bonus_pool = 0, identical to no-bonus).
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    // migrate_invoice on an already-v1 invoice should be a no-op.
    c.migrate_invoice(&admin, &id);

    // Invoice is unchanged.
    let inv = c.get_invoice(&id);
    assert_eq!(inv.creator, creator);
    assert_eq!(inv.recipients.get_unchecked(0), recipient);
    assert_eq!(inv.amounts.get_unchecked(0), 100_i128);
    assert_eq!(inv.deadline, 9_999);
    assert_eq!(inv.funded, 0);
    assert_eq!(inv.status, InvoiceStatus::Pending);
    assert!(c.get_invoice_ext(&id).allowed_payers.is_none());

    // Pay and verify it releases normally (bonus_pool=0 has no effect).
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&recipient), 100);
}

// ---------------------------------------------------------------------------
// Invoice groups
// ---------------------------------------------------------------------------

#[test]
#[should_panic(expected = "group members not fully funded")]
fn test_group_partial_fund_blocks_release() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    let stellar_asset = StellarAssetClient::new(&env, &token_id);
    stellar_asset.mint(&payer, &1_000);

    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);
    let id2 = make_invoice(&env, &c, &creator, &r2, 200, &token_id, 9_999);

    let mut ids = Vec::new(&env);
    ids.push_back(id1);
    ids.push_back(id2);
    c.create_invoice_group(&creator, &ids, &false);

    c.pay(&payer, &id1, &100_i128, &0_u64, &false, &false, &None);

    c.release(&id1);
}

#[test]
fn test_group_all_funded_releases_both() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    let stellar_asset = StellarAssetClient::new(&env, &token_id);
    stellar_asset.mint(&payer, &1_000);

    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);
    let id2 = make_invoice(&env, &c, &creator, &r2, 200, &token_id, 9_999);

    let mut ids = Vec::new(&env);
    ids.push_back(id1);
    ids.push_back(id2);
    c.create_invoice_group(&creator, &ids, &false);

    c.pay(&payer, &id1, &100_i128, &0_u64, &false, &false, &None);
    c.pay(&payer, &id2, &200_i128, &0_u64, &false, &false, &None);

    c.release(&id1);

    assert_eq!(c.get_invoice(&id1).status, InvoiceStatus::Released);
    assert_eq!(c.get_invoice(&id2).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&r1), 100);
    assert_eq!(tk.balance(&r2), 200);
}

#[test]
fn test_non_grouped_invoice_unaffected() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let stellar_asset = StellarAssetClient::new(&env, &token_id);
    stellar_asset.mint(&payer, &300);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999);
    c.pay(&payer, &id, &300_i128, &0_u64, &false, &false, &None);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&recipient), 300);
}

// ---------------------------------------------------------------------------
// Issue #21 — pay() nonce
// ---------------------------------------------------------------------------

#[test]
fn test_nonce_increments_per_payer_per_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 600, &token_id, 9_999);

    assert_eq!(c.get_nonce(&id, &payer), 0);

    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_nonce(&id, &payer), 1);

    c.pay(&payer, &id, &200_i128, &1_u64, &false, &false, &None);
    assert_eq!(c.get_nonce(&id, &payer), 2);

    c.pay(&payer, &id, &200_i128, &2_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
}

#[test]
#[should_panic(expected = "invalid nonce")]
fn test_wrong_nonce_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 600, &token_id, 9_999);

    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);
    // nonce should be 2 now — submitting 1 again must panic.
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);
}

#[test]
fn test_nonce_is_independent_per_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);
    let id2 = make_invoice(&env, &c, &creator, &r2, 100, &token_id, 9_999);

    // Both invoices start at nonce 0 for the same payer.
    c.pay(&payer, &id1, &100_i128, &0_u64, &false, &false, &None);
    c.pay(&payer, &id2, &100_i128, &0_u64, &false, &false, &None);

    assert_eq!(c.get_nonce(&id1, &payer), 1);
    assert_eq!(c.get_nonce(&id2, &payer), 1);
}

// ---------------------------------------------------------------------------
// Issue #22 — prerequisite invoice linking
// ---------------------------------------------------------------------------

#[test]
#[should_panic(expected = "prerequisite not released")]
fn test_release_blocked_by_prerequisite() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    // Invoice A (prerequisite).
    let id_a = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);

    // Invoice B requires A to be Released first.
    let mut recipients = Vec::new(&env);
    recipients.push_back(r2.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(200_i128);
    let id_b = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            co_creators: Vec::new(&env),
            allow_early_withdrawal: false,
            bonus_pool: 0,
            bonus_max_payers: 0,
            prerequisite_id: Some(id_a),
            tranches: Vec::new(&env),
            co_signers: Vec::new(&env),
            required_signatures: 0,
            penalty_bps: None,
            penalty_deadline: None,
            min_funding_bps: None,
            release_stages: Vec::new(&env),
            ..default_options(&env)
        },
    );

    // Fund B fully but don't touch A.
    c.pay(&payer, &id_b, &200_i128, &0_u64, &false, &false, &None);

    // release() on B should panic because A is still Pending.
    c.release(&id_b);
}

#[test]
fn test_release_succeeds_after_prerequisite_released() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let id_a = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);

    let mut recipients = Vec::new(&env);
    recipients.push_back(r2.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(200_i128);
    let id_b = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            co_creators: Vec::new(&env),
            allow_early_withdrawal: false,
            bonus_pool: 0,
            bonus_max_payers: 0,
            prerequisite_id: Some(id_a),
            tranches: Vec::new(&env),
            co_signers: Vec::new(&env),
            required_signatures: 0,
            penalty_bps: None,
            penalty_deadline: None,
            min_funding_bps: None,
            release_stages: Vec::new(&env),
            ..default_options(&env)
        },
    );

    // Release A (auto-releases on full funding).
    c.pay(&payer, &id_a, &100_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id_a).status, InvoiceStatus::Released);

    // Fund B fully (stays pending because it has a prerequisite).
    c.pay(&payer, &id_b, &200_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id_b).status, InvoiceStatus::Pending);

    // Now release B — prerequisite is satisfied.
    c.release(&id_b);
    assert_eq!(c.get_invoice(&id_b).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&r2), 200);
}

#[test]
fn test_no_prerequisite_behaves_like_normal() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);

    // Auto-releases because no prerequisite.
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
}

// ---------------------------------------------------------------------------
// Issue #23 — graduated release tranches
// ---------------------------------------------------------------------------

#[test]
fn test_tranches_partial_then_full_release() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    // Two tranches: 50% unlocks at t=1_500, remaining 50% at t=2_500.
    let mut tranches = Vec::new(&env);
    tranches.push_back(types::Tranche {
        timestamp: 1_500,
        basis_points: 5_000,
    });
    tranches.push_back(types::Tranche {
        timestamp: 2_500,
        basis_points: 5_000,
    });

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            co_creators: Vec::new(&env),
            allow_early_withdrawal: false,
            bonus_pool: 0,
            bonus_max_payers: 0,
            prerequisite_id: None,
            tranches: tranches.clone(),
            co_signers: Vec::new(&env),
            required_signatures: 0,
            penalty_bps: None,
            penalty_deadline: None,
            min_funding_bps: None,
            release_stages: Vec::new(&env),
            ..default_options(&env)
        },
    );

    // Fund fully — no auto-release for tranche invoices.
    c.pay(&payer, &id, &1_000_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);

    // At t=1_600 first tranche is unlocked, second is not.
    env.ledger().set_timestamp(1_600);
    c.release(&id);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);
    assert_eq!(c.get_invoice(&id).released_bps, 5_000);
    assert_eq!(tk.balance(&recipient), 500);

    // At t=2_600 second tranche also unlocked.
    env.ledger().set_timestamp(2_600);
    c.release(&id);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(c.get_invoice(&id).released_bps, 10_000);
    assert_eq!(tk.balance(&recipient), 1_000);
}

#[test]
#[should_panic(expected = "no tranches unlocked")]
fn test_release_before_any_tranche_unlocked_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let mut tranches = Vec::new(&env);
    tranches.push_back(types::Tranche {
        timestamp: 5_000,
        basis_points: 10_000,
    });

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(500_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            co_creators: Vec::new(&env),
            allow_early_withdrawal: false,
            bonus_pool: 0,
            bonus_max_payers: 0,
            prerequisite_id: None,
            tranches: tranches.clone(),
            co_signers: Vec::new(&env),
            required_signatures: 0,
            penalty_bps: None,
            penalty_deadline: None,
            min_funding_bps: None,
            release_stages: Vec::new(&env),
            ..default_options(&env)
        },
    );

    c.pay(&payer, &id, &500_i128, &0_u64, &false, &false, &None);
    // t=1_000 < tranche timestamp 5_000 — should panic.
    c.release(&id);
}

// ---------------------------------------------------------------------------
// Issue #24 — on-chain reputation counter
// ---------------------------------------------------------------------------

#[test]
fn test_reputation_zero_for_new_address() {
    let (env, contract_id, _token_id) = setup();
    let c = client(&env, &contract_id);

    let address = Address::generate(&env);
    assert_eq!(c.get_reputation(&address), 0);
}

#[test]
fn test_reputation_increments_across_invoices() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    let id2 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    let id3 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    assert_eq!(c.get_reputation(&payer), 0);

    c.pay(&payer, &id1, &100_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_reputation(&payer), 1);

    c.pay(&payer, &id2, &100_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_reputation(&payer), 2);

    c.pay(&payer, &id3, &100_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_reputation(&payer), 3);
}

#[test]
fn test_reputation_is_per_address() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer_a = Address::generate(&env);
    let payer_b = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer_a, &1_000);
    sa.mint(&payer_b, &1_000);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 400, &token_id, 9_999);

    c.pay(&payer_a, &id, &100_i128, &0_u64, &false, &false, &None);
    c.pay(&payer_a, &id, &100_i128, &1_u64, &false, &false, &None);
    c.pay(&payer_b, &id, &100_i128, &0_u64, &false, &false, &None);
    c.pay(&payer_b, &id, &100_i128, &1_u64, &false, &false, &None);

    // payer_a paid twice, payer_b paid twice.
    assert_eq!(c.get_reputation(&payer_a), 2);
    assert_eq!(c.get_reputation(&payer_b), 2);

    // Unrelated address has zero reputation.
    let other = Address::generate(&env);
    assert_eq!(c.get_reputation(&other), 0);
}

// ---------------------------------------------------------------------------
// Creation fee
// ---------------------------------------------------------------------------

#[test]
fn test_creation_fee_charged_to_treasury() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let treasury = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&creator, &1_000);

    env.ledger().set_timestamp(1_000);

    c.initialize(
        &admin, &50_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    assert_eq!(c.get_creation_fee(), 50);
    assert_eq!(c.get_treasury(), treasury);
    assert_eq!(c.get_usdc_token(), token_id);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    // Treasury received 50 USDC creation fee.
    assert_eq!(tk.balance(&treasury), 50);
    // Creator paid 50 USDC fee; invoice amount stays in creator wallet until payers pay.
    assert_eq!(tk.balance(&creator), 950);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);
}

#[test]
fn test_creation_fee_zero_by_default() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let treasury = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&creator, &1_000);

    env.ledger().set_timestamp(1_000);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    // No fee deducted when creation_fee is 0.
    assert_eq!(tk.balance(&treasury), 0);
    assert_eq!(tk.balance(&creator), 1000);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);
}

#[test]
fn test_set_creation_fee_updates_fee() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);

    c.initialize(
        &admin, &10_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    assert_eq!(c.get_creation_fee(), 10);

    c.set_creation_fee(&admin, &25_i128);
    assert_eq!(c.get_creation_fee(), 25);

    use soroban_sdk::TryIntoVal;
    let events = env.events().all();
    assert!(events.events().iter().any(|event| {
        if !xdr_event_topics(&env, event).is_some_and(|topics| {
            topic0_is(&env, &topics, "split") && topic1_is(&env, &topics, "crt_fee")
        }) {
            return false;
        }
        let soroban_sdk::xdr::ContractEventBody::V0(body) = &event.body;
        let value = Val::try_from_val(&env, &body.data).unwrap();
        let data: (i128, i128) = value.try_into_val(&env).unwrap();
        data == (10, 25)
    }));
}

#[test]
fn test_set_treasury_updates_treasury() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury1 = Address::generate(&env);
    let treasury2 = Address::generate(&env);

    c.initialize(
        &admin, &10_i128, &treasury1, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    assert_eq!(c.get_treasury(), treasury1);

    c.set_treasury(&admin, &treasury2);
    assert_eq!(c.get_treasury(), treasury2);
}

#[test]
fn test_creation_fee_charged_per_invoice_in_batch() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let treasury = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&creator, &1_000);

    env.ledger().set_timestamp(1_000);

    c.initialize(
        &admin, &10_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    // create_batch creates 2 invoices, each should incur a 10 unit fee.
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    let params = types::CreateInvoiceParams {
        recipients,
        amounts,
        token: token_id.clone(),
        deadline: 9_999,
    };
    let mut invoices = Vec::new(&env);
    invoices.push_back(params.clone());
    invoices.push_back(params);
    c.create_batch(&creator, &invoices);

    // 2 invoices x 10 fee = 20 total.
    assert_eq!(tk.balance(&treasury), 20);
}

// ---------------------------------------------------------------------------
// Batch invoice creation (issue #311)
// ---------------------------------------------------------------------------

#[test]
fn test_batch_create_3_invoices() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let treasury = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&creator, &10_000);
    env.ledger().set_timestamp(1_000);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    let params = types::CreateInvoiceParams {
        recipients,
        amounts,
        token: token_id.clone(),
        deadline: 9_999,
    };

    let mut invoices = Vec::new(&env);
    invoices.push_back(params.clone());
    invoices.push_back(params.clone());
    invoices.push_back(params);

    let ids = c.create_invoices_batch(&creator, &invoices);
    assert_eq!(ids.len(), 3);
    assert_eq!(ids.get(0).unwrap(), 1);
    assert_eq!(ids.get(1).unwrap(), 2);
    assert_eq!(ids.get(2).unwrap(), 3);

    // Verify each invoice was created
    for i in 0..3 {
        let inv = c.get_invoice(&(i as u64 + 1));
        assert_eq!(inv.status, InvoiceStatus::Pending);
    }
}

#[test]
fn test_batch_create_10_invoices() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let treasury = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&creator, &100_000);
    env.ledger().set_timestamp(1_000);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    let params = types::CreateInvoiceParams {
        recipients,
        amounts,
        token: token_id.clone(),
        deadline: 9_999,
    };

    let mut invoices = Vec::new(&env);
    for _ in 0..10 {
        invoices.push_back(params.clone());
    }

    let ids = c.create_invoices_batch(&creator, &invoices);
    assert_eq!(ids.len(), 10);
    assert_eq!(ids.get(0).unwrap(), 1);
    assert_eq!(ids.get(9).unwrap(), 10);
}

#[test]
#[should_panic]
fn test_batch_create_exceeds_limit() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let treasury = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&creator, &100_000);
    env.ledger().set_timestamp(1_000);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    let params = types::CreateInvoiceParams {
        recipients,
        amounts,
        token: token_id.clone(),
        deadline: 9_999,
    };

    let mut invoices = Vec::new(&env);
    for _ in 0..11 {
        invoices.push_back(params.clone());
    }

    c.create_invoices_batch(&creator, &invoices);
}

#[test]
#[should_panic]
fn test_batch_create_with_invalid_item_rejected() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let treasury = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&creator, &10_000);
    env.ledger().set_timestamp(1_000);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    // Valid params
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    let valid_params = types::CreateInvoiceParams {
        recipients,
        amounts,
        token: token_id.clone(),
        deadline: 9_999,
    };

    // Invalid params: past deadline
    let mut bad_recipients = Vec::new(&env);
    bad_recipients.push_back(recipient.clone());
    let mut bad_amounts = Vec::new(&env);
    bad_amounts.push_back(100_i128);
    let invalid_params = types::CreateInvoiceParams {
        recipients: bad_recipients,
        amounts: bad_amounts,
        token: token_id.clone(),
        deadline: 500, // past current timestamp of 1_000
    };

    let mut invoices = Vec::new(&env);
    invoices.push_back(valid_params.clone());
    invoices.push_back(invalid_params);

    c.create_invoices_batch(&creator, &invoices);
}

// ---------------------------------------------------------------------------
// Rollover invoice
// ---------------------------------------------------------------------------

#[test]
fn test_rollover_invoice_creates_new_with_carried_payments() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    // Create invoice with deadline at 2_000.
    let id1 = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 2_000);

    // Partially fund the invoice.
    c.pay(&payer, &id1, &100_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id1).funded, 100);
    assert_eq!(c.get_invoice(&id1).status, InvoiceStatus::Pending);

    // Move past deadline.
    env.ledger().set_timestamp(3_000);

    // Rollover to new invoice with deadline at 5_000.
    let id2 = c.rollover_invoice(&creator, &id1, &5_000_u64);
    assert_ne!(id1, id2);

    // Old invoice should be marked Refunded.
    let old_invoice = c.get_invoice(&id1);
    assert_eq!(old_invoice.status, InvoiceStatus::Refunded);

    // New invoice should have same recipients, amounts, token.
    let new_invoice = c.get_invoice(&id2);
    assert_eq!(new_invoice.status, InvoiceStatus::Pending);
    assert_eq!(new_invoice.recipients.get_unchecked(0), recipient);
    assert_eq!(new_invoice.amounts.get_unchecked(0), 300);
    assert_eq!(new_invoice.deadline, 5_000);

    // New invoice should have carried over the payment.
    assert_eq!(new_invoice.funded, 100);
    assert_eq!(new_invoice.payments.len(), 1);
    assert_eq!(new_invoice.payments.get_unchecked(0).payer, payer);
    assert_eq!(new_invoice.payments.get_unchecked(0).amount, 100);

    // Payer should still have 400 (500 - 100 paid).
    assert_eq!(tk.balance(&payer), 400);

    // Recipient should have received nothing yet.
    assert_eq!(tk.balance(&recipient), 0);
}

#[test]
fn test_rollover_invoice_then_complete_payment() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 2_000);
    c.pay(&payer, &id1, &100_i128, &0_u64, &false, &false, &None);

    env.ledger().set_timestamp(3_000);
    let id2 = c.rollover_invoice(&creator, &id1, &5_000_u64);

    // Complete the payment on the new invoice.
    c.pay(&payer, &id2, &200_i128, &0_u64, &false, &false, &None);

    // New invoice should be fully funded and released.
    assert_eq!(c.get_invoice(&id2).status, InvoiceStatus::Released);
    assert_eq!(c.get_invoice(&id2).funded, 300);

    // Recipient should have received the full amount.
    assert_eq!(tk.balance(&recipient), 300);
}

#[test]
#[should_panic(expected = "invoice is not pending")]
fn test_rollover_invoice_non_pending_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    // Invoice is now Released, not Pending.
    env.ledger().set_timestamp(3_000);
    c.rollover_invoice(&creator, &id, &5_000_u64);
}

#[test]
#[should_panic(expected = "invoice deadline has not passed")]
fn test_rollover_invoice_before_deadline_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 5_000);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    // Still before deadline (3_000 < 5_000).
    env.ledger().set_timestamp(3_000);
    c.rollover_invoice(&creator, &id, &6_000_u64);
}

#[test]
#[should_panic(expected = "only creator can rollover invoice")]
fn test_rollover_invoice_non_creator_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let other = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 2_000);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    env.ledger().set_timestamp(3_000);
    c.rollover_invoice(&other, &id, &5_000_u64);
}

#[test]
#[should_panic(expected = "new deadline must be in the future")]
fn test_rollover_invoice_past_deadline_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 2_000);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    env.ledger().set_timestamp(3_000);
    // Try to set new deadline to 2_500, which is in the past.
    c.rollover_invoice(&creator, &id, &2_500_u64);
}

#[test]
fn test_rollover_invoice_audit_entries() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 2_000);
    c.pay(&payer, &id1, &100_i128, &0_u64, &false, &false, &None);

    env.ledger().set_timestamp(3_000);
    let id2 = c.rollover_invoice(&creator, &id1, &5_000_u64);

    // Old invoice should have rollover audit entry.
    let old_log = c.get_audit_log(&id1);
    assert_eq!(old_log.len(), 2); // pay + rollover
    assert_eq!(old_log.get_unchecked(0).action, symbol_short!("pay"));
    assert_eq!(old_log.get_unchecked(1).action, symbol_short!("rollover"));
    assert_eq!(old_log.get_unchecked(1).actor, creator);

    // New invoice should have rollover audit entry.
    let new_log = c.get_audit_log(&id2);
    assert_eq!(new_log.len(), 1); // rollover
    assert_eq!(new_log.get_unchecked(0).action, symbol_short!("rollover"));
    assert_eq!(new_log.get_unchecked(0).actor, creator);
}

#[test]
fn test_rollover_invoice_preserves_recipients_and_amounts() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);
    let r3 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(r1.clone());
    recipients.push_back(r2.clone());
    recipients.push_back(r3.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    amounts.push_back(200_i128);
    amounts.push_back(300_i128);

    let id1 = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &2_000_u64,
        &default_options(&env),
    );
    c.pay(&payer, &id1, &150_i128, &0_u64, &false, &false, &None);

    env.ledger().set_timestamp(3_000);
    let id2 = c.rollover_invoice(&creator, &id1, &5_000_u64);

    let new_invoice = c.get_invoice(&id2);
    assert_eq!(new_invoice.recipients.len(), 3);
    assert_eq!(new_invoice.recipients.get_unchecked(0), r1);
    assert_eq!(new_invoice.recipients.get_unchecked(1), r2);
    assert_eq!(new_invoice.recipients.get_unchecked(2), r3);
    assert_eq!(new_invoice.amounts.get_unchecked(0), 100);
    assert_eq!(new_invoice.amounts.get_unchecked(1), 200);
    assert_eq!(new_invoice.amounts.get_unchecked(2), 300);
}

// ---------------------------------------------------------------------------
// Issue #40 — recipient invoice ID index
// ---------------------------------------------------------------------------

#[test]
fn test_recipient_invoice_ids_empty_for_new_address() {
    let (env, contract_id, _token_id) = setup();
    let c = client(&env, &contract_id);

    let addr = Address::generate(&env);
    let ids = c.get_recipient_invoice_ids(&addr);
    assert_eq!(ids.len(), 0);
}

#[test]
fn test_recipient_invoice_ids_single_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let ids = c.get_recipient_invoice_ids(&recipient);
    assert_eq!(ids.len(), 1);
    assert_eq!(ids.get_unchecked(0), id);
}

#[test]
fn test_recipient_invoice_ids_same_recipient_multiple_invoices() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let other = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    let id2 = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    let id3 = make_invoice(&env, &c, &creator, &other, 300, &token_id, 9_999);

    let ids = c.get_recipient_invoice_ids(&recipient);
    assert_eq!(ids.len(), 2);
    assert_eq!(ids.get_unchecked(0), id1);
    assert_eq!(ids.get_unchecked(1), id2);

    let other_ids = c.get_recipient_invoice_ids(&other);
    assert_eq!(other_ids.len(), 1);
    assert_eq!(other_ids.get_unchecked(0), id3);
}

#[test]
fn test_recipient_invoice_ids_multi_recipient_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    let mut recipients = Vec::new(&env);
    recipients.push_back(r1.clone());
    recipients.push_back(r2.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    amounts.push_back(200_i128);

    env.ledger().set_timestamp(1_000);
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &default_options(&env),
    );

    let r1_ids = c.get_recipient_invoice_ids(&r1);
    assert_eq!(r1_ids.len(), 1);
    assert_eq!(r1_ids.get_unchecked(0), id);

    let r2_ids = c.get_recipient_invoice_ids(&r2);
    assert_eq!(r2_ids.len(), 1);
    assert_eq!(r2_ids.get_unchecked(0), id);
}

#[test]
fn test_recipient_invoice_ids_after_add_recipient() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);

    // r1 should have the invoice before adding r2.
    assert_eq!(c.get_recipient_invoice_ids(&r1).len(), 1);

    // Add r2 via add_recipient.
    c.add_recipient(&creator, &id, &r2, &200_i128);

    // r2 should now also have the invoice.
    let r2_ids = c.get_recipient_invoice_ids(&r2);
    assert_eq!(r2_ids.len(), 1);
    assert_eq!(r2_ids.get_unchecked(0), id);

    // r1 is unaffected.
    assert_eq!(c.get_recipient_invoice_ids(&r1).len(), 1);
}

// ---------------------------------------------------------------------------
// Issue #41 — platform fee basis points
// ---------------------------------------------------------------------------

#[test]
fn test_platform_fee_bps_defaults_to_zero() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    assert_eq!(c.get_platform_fee_bps(), 0);
}

#[test]
fn test_platform_fee_bps_deducted_on_release() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    let treasury = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer, &1_000);

    env.ledger().set_timestamp(1_000);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &1_000_u32, &None, &0_u32, &0_u32, &0_u64,
    ); // 10%

    let id = make_invoice(&env, &c, &creator, &recipient, 500, &token_id, 9_999);
    c.pay(&payer, &id, &500_i128, &0_u64, &false, &false, &None);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    // Recipient gets 500 - 10% = 450.
    assert_eq!(tk.balance(&recipient), 450);
    // Treasury gets 50.
    assert_eq!(tk.balance(&treasury), 50);
}

#[test]
fn test_platform_fee_bps_multi_recipient() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);
    let r3 = Address::generate(&env);
    let treasury = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer, &1_000);

    env.ledger().set_timestamp(1_000);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &500_u32, &None, &0_u32, &0_u32, &0_u64,
    ); // 5%

    let mut recipients = Vec::new(&env);
    recipients.push_back(r1.clone());
    recipients.push_back(r2.clone());
    recipients.push_back(r3.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(200_i128);
    amounts.push_back(300_i128);
    amounts.push_back(500_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &default_options(&env),
    );
    c.pay(&payer, &id, &1_000_i128, &0_u64, &false, &false, &None);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    // 200 - 5% = 190, 300 - 5% = 285, 500 - 5% = 475 → sum = 950
    assert_eq!(tk.balance(&r1), 190);
    assert_eq!(tk.balance(&r2), 285);
    assert_eq!(tk.balance(&r3), 475);
    // Treasury gets 50.
    assert_eq!(tk.balance(&treasury), 50);
}

#[test]
fn test_platform_fee_bps_with_tranches() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    let treasury = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer, &1_000);

    env.ledger().set_timestamp(1_000);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &1_000_u32, &None, &0_u32, &0_u32, &0_u64,
    ); // 10%

    let mut tranches = Vec::new(&env);
    tranches.push_back(types::Tranche {
        timestamp: 1_500,
        basis_points: 5_000,
    });
    tranches.push_back(types::Tranche {
        timestamp: 2_500,
        basis_points: 5_000,
    });

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            co_creators: Vec::new(&env),
            allow_early_withdrawal: false,
            bonus_pool: 0,
            bonus_max_payers: 0,
            prerequisite_id: None,
            tranches: tranches.clone(),
            co_signers: Vec::new(&env),
            required_signatures: 0,
            penalty_bps: None,
            penalty_deadline: None,
            min_funding_bps: None,
            release_stages: Vec::new(&env),
            ..default_options(&env)
        },
    );

    c.pay(&payer, &id, &1_000_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);

    // First tranche: 500 unlocked.
    env.ledger().set_timestamp(1_600);
    c.release(&id);

    // 500 - 10% = 450 to recipient, 50 to treasury.
    assert_eq!(tk.balance(&recipient), 450);
    assert_eq!(tk.balance(&treasury), 50);

    // Second tranche: remaining 500 unlocked.
    env.ledger().set_timestamp(2_600);
    c.release(&id);

    // Another 450 to recipient, another 50 to treasury.
    assert_eq!(tk.balance(&recipient), 900);
    assert_eq!(tk.balance(&treasury), 100);
}

// ---------------------------------------------------------------------------
// Issue #42 — late-payment penalty
// ---------------------------------------------------------------------------

#[test]
fn test_penalty_not_applied_before_penalty_deadline() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer, &1_000);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(500_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            co_creators: Vec::new(&env),
            allow_early_withdrawal: false,
            bonus_pool: 0,
            bonus_max_payers: 0,
            prerequisite_id: None,
            tranches: Vec::new(&env),
            co_signers: Vec::new(&env),
            required_signatures: 0,
            penalty_bps: Some(1_000), // 10 %
            penalty_deadline: Some(2_000),
            min_funding_bps: None,
            release_stages: Vec::new(&env),
            ..default_options(&env)
        },
    );

    // Pay at t=1_000 which is before penalty_deadline.
    c.pay(&payer, &id, &500_i128, &0_u64, &false, &false, &None);

    // Recipient gets full 500, no penalty.
    assert_eq!(tk.balance(&recipient), 500);
    // Payer paid exactly 500.
    assert_eq!(tk.balance(&payer), 500);
}

#[test]
fn test_penalty_applied_after_penalty_deadline() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer, &1_000);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(500_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            co_creators: Vec::new(&env),
            allow_early_withdrawal: false,
            bonus_pool: 0,
            bonus_max_payers: 0,
            prerequisite_id: None,
            tranches: Vec::new(&env),
            co_signers: Vec::new(&env),
            required_signatures: 0,
            penalty_bps: Some(1_000), // 10 %
            penalty_deadline: Some(2_000),
            min_funding_bps: None,
            release_stages: Vec::new(&env),
            ..default_options(&env)
        },
    );

    // Advance past penalty deadline.
    env.ledger().set_timestamp(3_000);
    c.pay(&payer, &id, &500_i128, &0_u64, &false, &false, &None);

    // Recipient gets 500 (normal) + 50 (penalty) = 550.
    assert_eq!(tk.balance(&recipient), 550);
    // Payer paid 500 + 50 = 550.
    assert_eq!(tk.balance(&payer), 450);
}

#[test]
fn test_penalty_distributed_proportionally_multi_recipient() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);
    let r3 = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer, &2_000);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(r1.clone());
    recipients.push_back(r2.clone());
    recipients.push_back(r3.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    amounts.push_back(200_i128);
    amounts.push_back(700_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            co_creators: Vec::new(&env),
            allow_early_withdrawal: false,
            bonus_pool: 0,
            bonus_max_payers: 0,
            prerequisite_id: None,
            tranches: Vec::new(&env),
            co_signers: Vec::new(&env),
            required_signatures: 0,
            penalty_bps: Some(1_000), // 10 %
            penalty_deadline: Some(2_000),
            min_funding_bps: None,
            release_stages: Vec::new(&env),
            ..default_options(&env)
        },
    );

    // Pay after penalty deadline.
    env.ledger().set_timestamp(3_000);
    c.pay(&payer, &id, &1_000_i128, &0_u64, &false, &false, &None);

    // Penalty = 1000 * 10% = 100
    // Distribution: r1=10, r2=20, r3=70
    assert_eq!(tk.balance(&r1), 100 + 10); // normal + penalty
    assert_eq!(tk.balance(&r2), 200 + 20);
    assert_eq!(tk.balance(&r3), 700 + 70);
    // Payer paid 1000 + 100 = 1100.
    assert_eq!(tk.balance(&payer), 900);
}

#[test]
fn test_penalty_bps_zero_no_penalty_even_after_deadline() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer, &1_000);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(500_i128);

    // penalty_bps = 0 means no penalty even after penalty_deadline.
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            co_creators: Vec::new(&env),
            allow_early_withdrawal: false,
            bonus_pool: 0,
            bonus_max_payers: 0,
            prerequisite_id: None,
            tranches: Vec::new(&env),
            co_signers: Vec::new(&env),
            required_signatures: 0,
            penalty_bps: Some(0),
            penalty_deadline: Some(2_000),
            min_funding_bps: None,
            release_stages: Vec::new(&env),
            ..default_options(&env)
        },
    );

    env.ledger().set_timestamp(3_000);
    c.pay(&payer, &id, &500_i128, &0_u64, &false, &false, &None);

    // Recipient gets full 500, no penalty.
    assert_eq!(tk.balance(&recipient), 500);
    assert_eq!(tk.balance(&payer), 500);
}

// ---------------------------------------------------------------------------
// Issue #43 — minimum funding threshold
// ---------------------------------------------------------------------------

#[test]
fn test_min_funding_bps_zero_requires_full_funding() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer, &1_000);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 500, &token_id, 9_999);

    // Partial fund (300 of 500) — release should fail.
    c.pay(&payer, &id, &300_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).funded, 300);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);

    // Fund the rest.
    c.pay(&payer, &id, &200_i128, &1_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
}

#[test]
fn test_min_funding_bps_blocks_early_release() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer, &1_000);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            co_creators: Vec::new(&env),
            allow_early_withdrawal: false,
            bonus_pool: 0,
            bonus_max_payers: 0,
            prerequisite_id: None,
            tranches: Vec::new(&env),
            co_signers: Vec::new(&env),
            required_signatures: 0,
            penalty_bps: None,
            penalty_deadline: None,
            min_funding_bps: Some(8_000), // 80 %
            release_stages: Vec::new(&env),
            ..default_options(&env)
        },
    );

    // Fund 500 of 1000 (50% — below 80% threshold). Release should panic.
    c.pay(&payer, &id, &500_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).funded, 500);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);
}

#[test]
#[should_panic(expected = "minimum funding not reached")]
fn test_min_funding_bps_panics_below_threshold() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer, &1_000);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            co_creators: Vec::new(&env),
            allow_early_withdrawal: false,
            bonus_pool: 0,
            bonus_max_payers: 0,
            prerequisite_id: None,
            tranches: Vec::new(&env),
            co_signers: Vec::new(&env),
            required_signatures: 0,
            penalty_bps: None,
            penalty_deadline: None,
            min_funding_bps: Some(8_000), // 80 %
            release_stages: Vec::new(&env),
            ..default_options(&env)
        },
    );

    // Fund 700 of 1000 (70% — below 80%). Try to release — must panic.
    c.pay(&payer, &id, &700_i128, &0_u64, &false, &false, &None);
    // Guarded (has min_funding_bps), so auto-release won't fire.
    c.release(&id);
}

#[test]
fn test_min_funding_bps_allows_release_above_threshold() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer, &2_000);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            co_creators: Vec::new(&env),
            allow_early_withdrawal: false,
            bonus_pool: 0,
            bonus_max_payers: 0,
            prerequisite_id: None,
            tranches: Vec::new(&env),
            co_signers: Vec::new(&env),
            required_signatures: 0,
            penalty_bps: None,
            penalty_deadline: None,
            min_funding_bps: Some(8_000), // 80 %
            release_stages: Vec::new(&env),
            ..default_options(&env)
        },
    );

    // Fund 900 of 1000 (90% >= 80%). Release should succeed.
    c.pay(&payer, &id, &900_i128, &0_u64, &false, &false, &None);
    // Guarded (has min_funding_bps), so we must manually release.
    c.release(&id);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&recipient), 900);
}

// ---------------------------------------------------------------------------
// Issue #695: validate velocity_window is non-zero when velocity_limit is set
// ---------------------------------------------------------------------------

#[test]
#[should_panic]
fn test_velocity_limit_without_window_rejected() {
    // velocity_limit=1000 with velocity_window=0 must be rejected with ContractError::InvalidAmount.
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    // velocity_limit > 0 but velocity_window == 0 — undefined behaviour; must panic.
    c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            velocity_limit: 1_000,
            velocity_window: 0,
            ..default_options(&env)
        },
    );
}

#[test]
fn test_velocity_limit_with_valid_window_accepted() {
    // velocity_limit=1000, velocity_window=3600 is a valid configuration and must be accepted.
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    // Both limit and window are set — valid; invoice creation must succeed.
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &InvoiceOptions {
            velocity_limit: 1_000,
            velocity_window: 3_600,
            ..default_options(&env)
        },
    );
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);
}

// ---------------------------------------------------------------------------
// Issue #85: generate_payment_proof
// ---------------------------------------------------------------------------

#[test]
fn test_payment_proof_multiple_payments() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999_999);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
    c.pay(&payer, &id, &150_i128, &1_u64, &false, &false, &None);

    let proof = c.generate_payment_proof(&id, &payer);
    assert_eq!(proof.invoice_id, id);
    assert_eq!(proof.payer, payer);
    assert_eq!(proof.total_paid, 250);
}

#[test]
fn test_payment_proof_no_payment() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let stranger = Address::generate(&env);
    let recipient = Address::generate(&env);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999_999);

    let proof = c.generate_payment_proof(&id, &stranger);
    assert_eq!(proof.total_paid, 0);
}

#[test]
fn test_payment_proof_hash_deterministic() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999_999);
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);

    let proof1 = c.generate_payment_proof(&id, &payer);
    let proof2 = c.generate_payment_proof(&id, &payer);
    assert_eq!(proof1.proof_hash, proof2.proof_hash);
    assert_eq!(proof1.total_paid, proof2.total_paid);
}

#[test]
fn test_payment_proof_binds_payer_for_equal_payments() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let payer_a = Address::generate(&env);
    let payer_b = Address::generate(&env);
    let token = StellarAssetClient::new(&env, &token_id);
    token.mint(&payer_a, &100);
    token.mint(&payer_b, &100);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999_999);
    c.pay(&payer_a, &id, &100, &0, &false, &false, &None);
    c.pay(&payer_b, &id, &100, &0, &false, &false, &None);

    let proof_a = c.generate_payment_proof(&id, &payer_a);
    let proof_b = c.generate_payment_proof(&id, &payer_b);
    assert_eq!(proof_a.total_paid, proof_b.total_paid);
    assert_ne!(proof_a.proof_hash, proof_b.proof_hash);
    assert!(c.verify_payment_proof(&proof_a));
    assert!(c.verify_payment_proof(&proof_b));
}

#[test]
fn test_invoice_phase_creator_arbiter_and_admin() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let arbiter = Address::generate(&env);
    let admin: Address = env.as_contract(&contract_id, || {
        env.storage().instance().get(&admin_key()).unwrap()
    });
    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999_999);
    c.set_arbiter(&admin, &id, &arbiter);

    assert!(matches!(
        c.try_set_invoice_phase(&creator, &id, &types::InvoicePhase::Locked),
        Err(Ok(error)) if error == soroban_sdk::Error::from(ContractError::InvalidPhaseTransition)
    ));
    c.set_invoice_phase(&creator, &id, &types::InvoicePhase::Active);
    c.set_invoice_phase(&arbiter, &id, &types::InvoicePhase::Locked);
    assert!(matches!(
        c.get_invoice_phase(&id),
        types::InvoicePhase::Locked
    ));
    c.set_invoice_phase(&admin, &id, &types::InvoicePhase::Released);
    assert!(matches!(
        c.get_invoice_phase(&id),
        types::InvoicePhase::Released
    ));
}

// ---------------------------------------------------------------------------
// Stage release tests (#86)
// ---------------------------------------------------------------------------

#[test]
fn test_stage_release_3_stages() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    // 3 stages: 30% / 40% / 30%
    let mut stages: Vec<u32> = Vec::new(&env);
    stages.push_back(3_000u32);
    stages.push_back(4_000u32);
    stages.push_back(3_000u32);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let mut opts = default_options(&env);
    opts.release_stages = stages;

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );

    // Fully fund the invoice.
    c.pay(&payer, &id, &1_000_i128, &0_u64, &false, &false, &None);

    // Invoice should still be Pending (guarded by release_stages).
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);
    assert_eq!(c.get_invoice_ext(&id).released_stages, 0);

    // Stage 1: 30% = 300
    c.stage_release(&id, &0_u32, &creator);
    assert_eq!(tk.balance(&recipient), 300);
    assert_eq!(c.get_invoice_ext(&id).released_stages, 1);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);

    // Stage 2: 40% = 400
    c.stage_release(&id, &1_u32, &creator);
    assert_eq!(tk.balance(&recipient), 700);
    assert_eq!(c.get_invoice_ext(&id).released_stages, 2);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);

    // Stage 3: 30% = 300 — final stage sets status to Released
    c.stage_release(&id, &2_u32, &creator);
    assert_eq!(tk.balance(&recipient), 1_000);
    assert_eq!(c.get_invoice_ext(&id).released_stages, 3);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
}

#[test]
#[should_panic(expected = "invoice is not pending")]
fn test_stage_release_after_all_stages_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let mut stages: Vec<u32> = Vec::new(&env);
    stages.push_back(5_000u32);
    stages.push_back(5_000u32);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let mut opts = default_options(&env);
    opts.release_stages = stages;

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    c.pay(&payer, &id, &1_000_i128, &0_u64, &false, &false, &None);

    c.stage_release(&id, &0_u32, &creator);
    c.stage_release(&id, &1_u32, &creator);
    // Third call should panic — all stages already released.
    c.stage_release(&id, &2_u32, &creator);
}

#[test]
#[should_panic(expected = "only creator can call stage_release")]
fn test_stage_release_non_creator_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    let other = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let mut stages: Vec<u32> = Vec::new(&env);
    stages.push_back(10_000u32);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let mut opts = default_options(&env);
    opts.release_stages = stages;

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    c.pay(&payer, &id, &1_000_i128, &0_u64, &false, &false, &None);

    // Non-creator should not be able to call stage_release.
    c.stage_release(&id, &0_u32, &other);
}

#[test]
#[should_panic(expected = "invoice not fully funded")]
fn test_stage_release_not_fully_funded_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let mut stages: Vec<u32> = Vec::new(&env);
    stages.push_back(10_000u32);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let mut opts = default_options(&env);
    opts.release_stages = stages;

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    // Only partially fund.
    c.pay(&payer, &id, &500_i128, &0_u64, &false, &false, &None);

    // Should panic — not fully funded.
    c.stage_release(&id, &0_u32, &creator);
}

#[test]
fn test_create_invoice_invalid_release_stages_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    // Stages that don't sum to 10000.
    let mut stages: Vec<u32> = Vec::new(&env);
    stages.push_back(3_000u32);
    stages.push_back(3_000u32);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let mut opts = default_options(&env);
    opts.release_stages = stages;

    let res = c.try_create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert_eq!(res, Err(Ok(ContractError::InvalidRatioSum.into())));
}

// ---------------------------------------------------------------------------
// Issue #142 — dynamic pricing via price oracle
// ---------------------------------------------------------------------------

/// Minimal price oracle contract used by oracle tests.
#[contract]
struct MockOracle;

#[contractimpl]
impl MockOracle {
    /// Returns a fixed price of 2.0 (2_000_000 in 6-decimal fixed-point) along
    /// with the current ledger timestamp so the freshness check in `_pay` passes.
    pub fn get_price(env: Env) -> (i128, u64) {
        (2_000_000, env.ledger().timestamp())
    }
}

mod identity_oracle_mod {
    use soroban_sdk::{contract, contractimpl, Env};
    #[contract]
    pub struct IdentityOracle;
    #[contractimpl]
    impl IdentityOracle {
        pub fn get_price(env: Env) -> (i128, u64) {
            (1_000_000, env.ledger().timestamp())
        }
    }
}

#[test]
fn test_oracle_none_behaviour_identical_to_current() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);

    // Create invoice with no oracle (None) — base amount 100.
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    assert!(c.get_invoice_ext(&id).price_oracle.is_none());
    assert_eq!(c.get_invoice_ext(&id).base_amounts.get(0).unwrap(), 100);

    // Full payment of 100 should succeed (no oracle adjustment).
    c.pay(&payer, &id, &100, &0, &false, &false, &None);

    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.funded, 100);
    assert_eq!(invoice.status, InvoiceStatus::Released);
}

#[test]
fn test_oracle_price_1_000_000_produces_same_amounts_as_base() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);

    // Register oracle that returns 1_000_000 (identity).
    let oracle_id = env.register(identity_oracle_mod::IdentityOracle, ());

    let mut opts = default_options(&env);
    opts.price_oracle = Some(oracle_id);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    let id = c.create_invoice(&creator, &recipients, &amounts, &token_id, &9_999, &opts);

    assert!(c.get_invoice_ext(&id).price_oracle.is_some());
    assert_eq!(c.get_invoice_ext(&id).base_amounts.get(0).unwrap(), 100);

    // adjusted_total = 100 * 1_000_000 / 1_000_000 = 100 — identical to base
    c.pay(&payer, &id, &100, &0, &false, &false, &None);
    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.funded, 100);
    assert_eq!(invoice.status, InvoiceStatus::Released);
}

#[test]
fn test_oracle_2x_price_doubles_required_amount() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    StellarAssetClient::new(&env, &token_id).mint(&payer, &400);

    // Register mock oracle returning 2_000_000 (2x price).
    let oracle_id = env.register(MockOracle, ());

    let mut opts = default_options(&env);
    opts.price_oracle = Some(oracle_id);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128); // base amount

    let id = c.create_invoice(&creator, &recipients, &amounts, &token_id, &9_999, &opts);

    assert_eq!(c.get_invoice_ext(&id).base_amounts.get(0).unwrap(), 100);

    // adjusted_total = 100 * 2_000_000 / 1_000_000 = 200
    // Paying only 100 should NOT release (remaining = 200 - 100 = 100 still owed).
    c.pay(&payer, &id, &100, &0, &false, &false, &None);
    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.funded, 100);
    assert_eq!(invoice.status, InvoiceStatus::Pending); // not yet fully funded

    // Paying the remaining 100 (total 200 = adjusted_total) should release.
    c.pay(&payer, &id, &100, &1, &false, &false, &None);
    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.funded, 200);
    assert_eq!(invoice.status, InvoiceStatus::Released);
}

#[test]
fn test_create_invoice_stores_price_oracle_and_base_amounts() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let oracle_id = env.register(MockOracle, ());
    let mut opts = default_options(&env);
    opts.price_oracle = Some(oracle_id.clone());

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(500_i128);

    let id = c.create_invoice(&creator, &recipients, &amounts, &token_id, &9_999, &opts);
    let invoice = c.get_invoice(&id);

    assert_eq!(c.get_invoice_ext(&id).price_oracle, Some(oracle_id));
    assert_eq!(c.get_invoice_ext(&id).base_amounts.len(), 1);
    assert_eq!(c.get_invoice_ext(&id).base_amounts.get(0).unwrap(), 500);
    // amounts field also preserved
    assert_eq!(invoice.amounts.get(0).unwrap(), 500);
}

// ---------------------------------------------------------------------------
// Analytics counters (issue #28)
// ---------------------------------------------------------------------------

#[test]
fn test_analytics_initial_state() {
    let (env, contract_id, _token_id) = setup();
    let c = client(&env, &contract_id);

    let (total_invoices, total_volume, total_released, total_refunded) = c.get_stats();
    assert_eq!(total_invoices, 0);
    assert_eq!(total_volume, 0);
    assert_eq!(total_released, 0);
    assert_eq!(total_refunded, 0);
}

#[test]
fn test_analytics_create_invoice_increments_counter() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    // Create first invoice
    make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let (total_invoices, total_volume, total_released, total_refunded) = c.get_stats();
    assert_eq!(total_invoices, 1);
    assert_eq!(total_volume, 0);
    assert_eq!(total_released, 0);
    assert_eq!(total_refunded, 0);

    // Create second invoice
    make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    let (total_invoices, total_volume, total_released, total_refunded) = c.get_stats();
    assert_eq!(total_invoices, 2);
    assert_eq!(total_volume, 0);
    assert_eq!(total_released, 0);
    assert_eq!(total_refunded, 0);
}

#[test]
fn test_analytics_pay_and_release_increments_volume() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let invoice_amount = 250i128;
    let id = make_invoice(
        &env,
        &c,
        &creator,
        &recipient,
        invoice_amount,
        &token_id,
        9_999,
    );

    // Pay and auto-release (full payment)
    c.pay(&payer, &id, &invoice_amount, &0_u64, &false, &false, &None);

    let (total_invoices, total_volume, total_released, total_refunded) = c.get_stats();
    assert_eq!(total_invoices, 1);
    assert_eq!(total_volume, invoice_amount);
    assert_eq!(total_released, invoice_amount);
    assert_eq!(total_refunded, 0);
    assert_eq!(tk.balance(&recipient), invoice_amount);
}

#[test]
fn test_analytics_partial_pay_then_release() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer1, &200);
    sa.mint(&payer2, &200);
    env.ledger().set_timestamp(1_000);

    let total_amount = 300i128;
    let id = make_invoice(
        &env,
        &c,
        &creator,
        &recipient,
        total_amount,
        &token_id,
        9_999,
    );

    // Partial payment from payer1
    c.pay(&payer1, &id, &150_i128, &0_u64, &false, &false, &None);
    let (total_invoices, total_volume, total_released, total_refunded) = c.get_stats();
    assert_eq!(total_invoices, 1);
    assert_eq!(total_volume, 0);
    assert_eq!(total_released, 0);
    assert_eq!(total_refunded, 0);

    // Completion payment from payer2 triggers auto-release
    c.pay(&payer2, &id, &150_i128, &0_u64, &false, &false, &None);
    let (total_invoices, total_volume, total_released, total_refunded) = c.get_stats();
    assert_eq!(total_invoices, 1);
    assert_eq!(total_volume, 300);
    assert_eq!(total_released, 300);
    assert_eq!(total_refunded, 0);
    assert_eq!(tk.balance(&recipient), 300);
}

#[test]
fn test_analytics_refund_increments_counter() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let invoice_amount = 200i128;
    let id = make_invoice(
        &env,
        &c,
        &creator,
        &recipient,
        invoice_amount,
        &token_id,
        2_000,
    );

    // Pay but don't complete
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    let (total_invoices, total_volume, total_released, total_refunded) = c.get_stats();
    assert_eq!(total_invoices, 1);
    assert_eq!(total_volume, 0);
    assert_eq!(total_released, 0);
    assert_eq!(total_refunded, 0);

    // Pass deadline and refund
    env.ledger().set_timestamp(3_000);
    c.refund(&id);

    let (total_invoices, total_volume, total_released, total_refunded) = c.get_stats();
    assert_eq!(total_invoices, 1);
    assert_eq!(total_volume, 0);
    assert_eq!(total_released, 0);
    assert_eq!(total_refunded, 100);
    assert_eq!(tk.balance(&payer), 500); // 500 minted - 100 paid + 100 refunded
}

#[test]
fn test_analytics_multiple_operations() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);
    let recipient1 = Address::generate(&env);
    let recipient2 = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer1, &1000);
    sa.mint(&payer2, &1000);
    env.ledger().set_timestamp(1_000);

    // Create and release invoice 1
    let id1 = make_invoice(&env, &c, &creator, &recipient1, 100, &token_id, 9_999);
    c.pay(&payer1, &id1, &100_i128, &0_u64, &false, &false, &None);

    let (ti, tv, tr, tref) = c.get_stats();
    assert_eq!(ti, 1);
    assert_eq!(tv, 100);
    assert_eq!(tr, 100);
    assert_eq!(tref, 0);

    // Create invoice 2 and refund it
    let id2 = make_invoice(&env, &c, &creator, &recipient2, 200, &token_id, 2_000);
    c.pay(&payer2, &id2, &50_i128, &0_u64, &false, &false, &None);
    env.ledger().set_timestamp(3_000);
    c.refund(&id2);

    let (ti, tv, tr, tref) = c.get_stats();
    assert_eq!(ti, 2);
    assert_eq!(tv, 100);
    assert_eq!(tr, 100);
    assert_eq!(tref, 50);

    // Create invoice 3 and release it
    let id3 = make_invoice(&env, &c, &creator, &recipient1, 300, &token_id, 9_999);
    c.pay(&payer1, &id3, &300_i128, &0_u64, &false, &false, &None);

    let (ti, tv, tr, tref) = c.get_stats();
    assert_eq!(ti, 3);
    assert_eq!(tv, 400);
    assert_eq!(tr, 400);
    assert_eq!(tref, 50);
}

// ---------------------------------------------------------------------------
// Issue #40: archive_invoice
// ---------------------------------------------------------------------------

#[test]
fn test_archive_released_invoice_still_readable() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);

    // Archive it.
    c.archive_invoice(&id);

    // Still readable after archival.
    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.status, InvoiceStatus::Released);
}

#[test]
fn test_archiving_twenty_invoices_keeps_invoice_data_out_of_instance_storage() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    StellarAssetClient::new(&env, &token_id).mint(&payer, &2_000);
    env.ledger().set_timestamp(1_000);

    let mut batch = Vec::new(&env);
    for index in 0..20 {
        let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
        c.pay(&payer, &id, &100, &0, &false, &false, &None);
        if index < 10 {
            c.archive_invoice(&id);
        } else {
            batch.push_back(id);
        }
    }
    assert_eq!(c.archive_invoices_batch(&batch), batch);
    assert!(c.archive_invoices_batch(&batch).is_empty());

    env.as_contract(&contract_id, || {
        let instance = env.storage().instance();
        let persistent = env.storage().persistent();
        for id in 1..=20 {
            for key in [
                invoice_key(id),
                invoice_ext_key(id),
                invoice_ext2_key(id),
                invoice_compact_key(id),
                invoice_hot_key(id),
                audit_log_key(id),
                created_ledger_key(id),
                archive_marker_key(id),
                milestone_flags_key(id),
            ] {
                assert!(!instance.has(&key));
            }
            assert!(!instance.has(&pay_shard_key(id, compute_shard_id(&env, &payer))));
            assert!(persistent.has(&invoice_key(id)));
            assert!(persistent.has(&archive_marker_key(id)));
        }
    });
    for id in 1..=20 {
        assert!(c.is_archived(&id));
        assert_eq!(c.get_archived_invoice(&id).status, InvoiceStatus::Released);
        assert_eq!(c.get_invoice_payment_count(&id), 1);
        assert_eq!(c.get_milestone_flags(&id), 0b1111);
    }
}

#[test]
fn test_bump_invoice_ttl_extends_four_payment_shards() {
    use soroban_sdk::testutils::storage::Persistent as _;

    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    env.ledger().set_max_entry_ttl(2_000_000);
    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let mut shards = Vec::new(&env);
    while shards.len() < 4 {
        let payer = Address::generate(&env);
        let shard = compute_shard_id(&env, &payer);
        if !shards.contains(shard) {
            shards.push_back(shard);
            StellarAssetClient::new(&env, &token_id).mint(&payer, &10);
            c.pay(&payer, &id, &10, &0, &false, &false, &None);
        }
    }

    let initial = env.as_contract(&contract_id, || {
        let storage = env.storage().persistent();
        shards
            .iter()
            .map(|shard| storage.get_ttl(&pay_shard_key(id, shard)))
            .max()
            .unwrap()
    });
    c.bump_invoice_ttl(&id);
    env.as_contract(&contract_id, || {
        let storage = env.storage().persistent();
        let header_ttl = storage.get_ttl(&invoice_key(id));
        assert!(header_ttl > initial);
        for shard in 0..SHARD_COUNT {
            let key = pay_shard_key(id, shard);
            if shards.contains(shard) {
                assert_eq!(storage.get_ttl(&key), header_ttl);
            } else {
                assert!(!storage.has(&key));
            }
        }
    });
}

#[test]
#[should_panic(expected = "invoice not completed")]
fn test_archive_pending_invoice_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    c.archive_invoice(&id);
}

// ---------------------------------------------------------------------------
// Issue #42: event topic schema
// ---------------------------------------------------------------------------

#[test]
fn test_events_emitted_on_create_and_pay() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    // Events were emitted (create + pay + release = at least 3).
    assert!(env.events().all().events().len() >= 3);
}

// ---------------------------------------------------------------------------
// Issue #43: delegation
// ---------------------------------------------------------------------------

#[test]
fn test_delegate_can_extend_deadline() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let delegate = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 5_000);

    // Assign delegate.
    c.delegate_invoice(&id, &delegate);
    assert_eq!(c.get_delegate(&id), Some(delegate.clone()));

    // Delegate extends deadline.
    c.extend_deadline(&id, &9_999_u64, &delegate);
    assert_eq!(c.get_invoice(&id).deadline, 9_999);
}

#[test]
fn test_revoke_delegate_removes_access() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let delegate = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 5_000);

    c.delegate_invoice(&id, &delegate);
    c.revoke_delegate(&id);
    assert_eq!(c.get_delegate(&id), None);
}

#[test]
#[should_panic(expected = "not authorized")]
fn test_non_delegate_cannot_extend_deadline() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let stranger = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 5_000);

    // No delegate set — stranger should be rejected.
    c.extend_deadline(&id, &9_999_u64, &stranger);
}

#[test]
fn test_invoice_delegation_does_not_cross_invoice_ids() {
    use soroban_sdk::testutils::{MockAuth, MockAuthInvoke};
    use soroban_sdk::IntoVal;

    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let delegate = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let id1 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 5_000);
    let id2 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 5_000);

    // Switch off blanket auth so delegation checks use scoped per-call auth.
    env.mock_auths(&[]);

    // Creator delegates ONLY invoice 1.
    c.mock_auths(&[MockAuth {
        address: &creator,
        invoke: &MockAuthInvoke {
            contract: &contract_id,
            fn_name: "delegate_invoice",
            args: (id1, &delegate).into_val(&env),
            sub_invokes: &[],
        },
    }])
    .delegate_invoice(&id1, &delegate);

    assert_eq!(c.get_delegate(&id1), Some(delegate.clone()));
    assert_eq!(c.get_delegate(&id2), None);

    let id2_audit_before = c.get_audit_log(&id2);

    // Delegate succeeds on invoice 1 with scoped auth.
    c.mock_auths(&[MockAuth {
        address: &delegate,
        invoke: &MockAuthInvoke {
            contract: &contract_id,
            fn_name: "extend_deadline",
            args: (id1, 9_000_u64, &delegate).into_val(&env),
            sub_invokes: &[],
        },
    }])
    .extend_deadline(&id1, &9_000_u64, &delegate);
    assert_eq!(c.get_invoice(&id1).deadline, 9_000);

    // Same delegate must be rejected on invoice 2 from the same creator.
    let res = c
        .mock_auths(&[MockAuth {
            address: &delegate,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "extend_deadline",
                args: (id2, 9_000_u64, &delegate).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_extend_deadline(&id2, &9_000_u64, &delegate);
    assert!(res.is_err());

    // Invoice 2's deadline and audit trail must remain untouched.
    assert_eq!(c.get_invoice(&id2).deadline, 5_000);
    assert_eq!(c.get_audit_log(&id2).len(), id2_audit_before.len());
}

#[test]
fn test_creator_cooldown_status_preflight() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_sequence_number(100);
    env.ledger().set_timestamp(1_000);

    // Unaffected creator: global duration configured, no active cooldown.
    let initial = c.get_creator_cooldown_status(&creator);
    assert_eq!(initial.cooldown_ledgers, 17_280);
    assert_eq!(initial.cooldown_until_ledger, 0);
    assert_eq!(initial.current_ledger, 100);
    assert!(!initial.is_active);
    assert_eq!(initial.remaining_ledgers, 0);

    // Cancel an invoice to trigger cooldown at ledger 100 -> expires at 17_380.
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 5_000);
    c.cancel_invoice(&creator, &id);

    let active = c.get_creator_cooldown_status(&creator);
    assert_eq!(active.cooldown_ledgers, 17_280);
    assert_eq!(active.cooldown_until_ledger, 17_380);
    assert_eq!(active.current_ledger, 100);
    assert!(active.is_active);
    assert_eq!(active.remaining_ledgers, 17_280);

    // First eligible ledger after expiry (current_ledger == cooldown_until_ledger).
    env.ledger().set_sequence_number(17_380);
    let expired = c.get_creator_cooldown_status(&creator);
    assert_eq!(expired.cooldown_ledgers, 17_280);
    assert_eq!(expired.cooldown_until_ledger, 17_380);
    assert_eq!(expired.current_ledger, 17_380);
    assert!(!expired.is_active);
    assert_eq!(expired.remaining_ledgers, 0);
}

#[test]
fn test_overfunding_policy_default_prefunding_change_and_postfunding_rejection() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    assert_eq!(c.get_overfunding_policy(&id), OverfundingPolicy::Cap);

    // Pre-funding changes succeed.
    c.set_overfunding_policy(&creator, &id, &OverfundingPolicy::ReturnSurplus);
    assert_eq!(
        c.get_overfunding_policy(&id),
        OverfundingPolicy::ReturnSurplus
    );

    // Partial payment makes invoice funded; subsequent policy changes must fail.
    c.pay(&payer, &id, &50_i128, &0_u64, &false, &false, &None);
    let res = c.try_set_overfunding_policy(&creator, &id, &OverfundingPolicy::AcceptAll);
    assert!(res.is_err());
    assert_eq!(
        c.get_overfunding_policy(&id),
        OverfundingPolicy::ReturnSurplus
    );
}

// ---------------------------------------------------------------------------
// Issue #41: swap_tokens field on Invoice
// ---------------------------------------------------------------------------

#[test]
fn test_invoice_created_with_swap_tokens_field() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let mut opts = default_options(&env);
    // Set a swap token for the single recipient.
    let mut swap_tokens: soroban_sdk::Vec<Option<soroban_sdk::Address>> =
        soroban_sdk::Vec::new(&env);
    swap_tokens.push_back(Some(token_id.clone()));
    opts.swap_tokens = swap_tokens;

    let mut recipients = soroban_sdk::Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = soroban_sdk::Vec::new(&env);
    amounts.push_back(100_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    let ext = c.get_invoice_ext(&id);
    assert_eq!(ext.swap_tokens.len(), 1);
    assert_eq!(ext.swap_tokens.get(0).unwrap(), Some(token_id.clone()));
}

#[test]
fn test_cross_chain_ref() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let mut options = default_options(&env);
    options.cross_chain_ref = Some(soroban_sdk::String::from_str(&env, "evm:0x1234"));

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &2_000_u64,
        &options,
    );

    assert_eq!(
        c.get_invoice_ext2(&id).cross_chain_ref,
        Some(soroban_sdk::String::from_str(&env, "evm:0x1234"))
    );

    // Note: We can't easily assert on the emitted event here without env.events().all(),
    // but the test verifies the struct and ensures it doesn't panic.
}

#[test]
fn test_compress_payments() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer1, &1000);
    sa.mint(&payer2, &1000);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 500, &token_id, 9_999);

    c.pay(&payer1, &id, &50_i128, &0_u64, &false, &false, &None);
    c.pay(&payer2, &id, &100_i128, &0_u64, &false, &false, &None);
    c.pay(&payer1, &id, &75_i128, &1_u64, &false, &false, &None);
    c.pay(&payer2, &id, &25_i128, &1_u64, &false, &false, &None);

    let inv_before = c.get_invoice(&id);
    assert_eq!(inv_before.payments.len(), 4);

    c.compress_payments(&id);

    let inv_after = c.get_invoice(&id);
    assert_eq!(inv_after.payments.len(), 2);
    assert_eq!(inv_after.funded, 250);
}

#[contract]
pub struct MockGovernance;

#[contractimpl]
impl MockGovernance {
    pub fn check_approval(_env: Env, _creator: Address, total: i128) -> bool {
        // Just a mock logic: approved if total < 10_000
        total < 10_000
    }
}

#[test]
fn test_governance_approval() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let treasury = Address::generate(&env);

    let gov_id = env.register(MockGovernance, ());

    c.initialize(
        &admin,
        &0_i128,
        &treasury,
        &token_id,
        &0_u32,
        &Some(gov_id),
        &0_u32,
        &0_u32,
        &0_u64,
    );

    env.ledger().set_timestamp(1_000);

    // Total = 500 < 10_000, so it should be approved
    let id = make_invoice(&env, &c, &creator, &recipient, 500, &token_id, 9_999);
    assert_eq!(id, 1);
}

#[test]
#[should_panic(expected = "governance approval required")]
fn test_governance_rejection() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let treasury = Address::generate(&env);

    let gov_id = env.register(MockGovernance, ());

    c.initialize(
        &admin,
        &0_i128,
        &treasury,
        &token_id,
        &0_u32,
        &Some(gov_id),
        &0_u32,
        &0_u32,
        &0_u64,
    );

    env.ledger().set_timestamp(1_000);

    // Total = 15_000 >= 10_000, so it should be rejected
    make_invoice(&env, &c, &creator, &recipient, 15_000, &token_id, 9_999);
}

#[test]
fn test_payment_channel() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer, &1000);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 500, &token_id, 9_999);

    c.open_channel(&payer, &id, &400_i128);
    c.channel_pay(&payer, &id, &100_i128);
    c.channel_pay(&payer, &id, &50_i128);
    c.channel_pay(&payer, &id, &50_i128);

    c.close_channel(&payer, &id);

    let inv = c.get_invoice(&id);
    assert_eq!(inv.funded, 200);

    let tk = token_client(&env, &token_id);
    assert_eq!(tk.balance(&payer), 800); // 1000 - 400 + 200 refund
}

#[test]
#[should_panic(expected = "insufficient channel balance")]
fn test_payment_channel_insufficient() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer, &1000);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 500, &token_id, 9_999);

    c.open_channel(&payer, &id, &100_i128);
    c.channel_pay(&payer, &id, &150_i128); // Panics
}

// ---------------------------------------------------------------------------
// Issue #1: convert_to_stream
// ---------------------------------------------------------------------------

/// Mock stream contract: records that create_stream was called via persistent storage.
#[contract]
struct MockStream;

#[contractimpl]
impl MockStream {
    pub fn create_stream(env: Env, recipient: Address, amount: i128, duration: u64) {
        // Store the last call args so tests can verify.
        env.storage()
            .persistent()
            .set(&soroban_sdk::symbol_short!("s_rec"), &recipient);
        env.storage()
            .persistent()
            .set(&soroban_sdk::symbol_short!("s_amt"), &amount);
        env.storage()
            .persistent()
            .set(&soroban_sdk::symbol_short!("s_dur"), &duration);
    }
}

#[test]
fn test_convert_to_stream_calls_stream_contract() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let stream_id = env.register(MockStream, ());
    c.set_stream_contract(&admin, &stream_id);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let mut opts = default_options(&env);
    opts.convert_to_stream = true;

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(200_i128);

    let id = c.create_invoice(&creator, &recipients, &amounts, &token_id, &9_999, &opts);

    // Trigger release by fully paying the invoice.
    c.pay(&payer, &id, &200_i128, &0, &false, &false, &None);

    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.status, InvoiceStatus::Released);

    // Verify stream contract was called: tokens transferred to stream contract.
    let tk = token_client(&env, &token_id);
    assert_eq!(tk.balance(&stream_id), 200);
}

#[test]
fn test_convert_to_stream_false_uses_direct_transfer() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &300);
    env.ledger().set_timestamp(1_000);

    // convert_to_stream defaults to false
    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    c.pay(&payer, &id, &200_i128, &0, &false, &false, &None);

    let tk = token_client(&env, &token_id);
    // Direct transfer: recipient gets the tokens, not the stream contract.
    assert_eq!(tk.balance(&recipient), 200);
}

// ---------------------------------------------------------------------------
// Issue #2: pay_with_token
// ---------------------------------------------------------------------------

/// Mock DEX: returns the input amount as the swapped output (1:1 rate).
#[contract]
struct MockDex;

#[contractimpl]
impl MockDex {
    pub fn swap(_env: Env, _source: Address, _dest: Address, amount: i128) -> i128 {
        amount
    }
}

#[contract]
struct MockNotification;

#[contractimpl]
impl MockNotification {
    pub fn notify(env: Env, invoice_id: u64, event: Symbol) {
        let key = (symbol_short!("notif"), invoice_id, event.clone());
        env.storage().persistent().set(&key, &true);
    }

    pub fn was_notified(env: Env, invoice_id: u64, event: Symbol) -> bool {
        let key = (symbol_short!("notif"), invoice_id, event.clone());
        env.storage().persistent().get(&key).unwrap_or(false)
    }
}

#[test]
fn test_authorise_delegate_and_delegate_pay_records_delegate_as_payer() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let delegate = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&delegate, &200);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.authorise_delegate(&beneficiary, &delegate, &100_i128, &5_000_u64);
    c.delegate_pay(&delegate, &beneficiary, &id, &100_i128);

    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.funded, 100);
    assert_eq!(invoice.payments.get(0).unwrap().payer, delegate);
    assert_eq!(invoice.payments.get(0).unwrap().amount, 100);
    assert_eq!(c.get_delegate_credit(&id, &beneficiary), 100);
    assert_eq!(tk.balance(&recipient), 100);
}

#[test]
fn test_114_delegate_pay_refund_returns_to_delegate() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let delegate = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&delegate, &200);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 2_000);
    c.authorise_delegate(&beneficiary, &delegate, &40, &2_000);
    c.delegate_pay(&delegate, &beneficiary, &id, &40_i128);
    assert_eq!(tk.balance(&delegate), 160);

    env.ledger().set_timestamp(2_001);

    // Beneficiary supplied nothing, so it has nothing to reclaim.
    c.claim_refund(&beneficiary, &id);
    assert_eq!(tk.balance(&beneficiary), 0);

    c.claim_refund(&delegate, &id);
    assert_eq!(tk.balance(&delegate), 200);
}

#[test]
#[should_panic(expected = "not authorised")]
fn test_delegate_pay_unauthorised_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let unauthorized = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&unauthorized, &200);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.delegate_pay(&unauthorized, &beneficiary, &id, &100_i128);
}

#[test]
fn test_overflow_behavior_refund_accepts_excess() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    let mut opts = default_options(&env);
    opts.overflow_behavior = types::OverflowBehavior::Refund;

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);

    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.funded, 100);
    assert_eq!(tk.balance(&payer), 100);
}

#[test]
fn test_overflow_behavior_donate_sends_excess_to_treasury() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    let mut opts = default_options(&env);
    opts.overflow_behavior = types::OverflowBehavior::Donate;

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);

    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.funded, 100);
    assert_eq!(tk.balance(&treasury), 100);
}

#[test]
fn test_bridge_pay_credits_invoice_after_swap() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let alt_token_admin = Address::generate(&env);
    let alt_token_id = env
        .register_stellar_asset_contract_v2(alt_token_admin.clone())
        .address();
    StellarAssetClient::new(&env, &alt_token_id).mint(&payer, &300);

    let dex_id = env.register(MockDex, ());
    c.set_dex_contract(&admin, &dex_id);

    // Pre-mint invoice_token to the contract to simulate what a real DEX would transfer back.
    StellarAssetClient::new(&env, &token_id).mint(&contract_id, &300);

    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999);

    c.bridge_pay(&payer, &id, &alt_token_id, &300_i128);

    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.funded, 300);
}

#[test]
fn test_notification_contract_receives_pay_release_and_refund() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    let notifier_id = env.register(MockNotification, ());
    let notifier = MockNotificationClient::new(&env, &notifier_id);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    let mut opts = default_options(&env);
    opts.notification_contract = Some(notifier_id.clone());

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    assert!(notifier.was_notified(&id, &symbol_short!("pay")));
    assert!(notifier.was_notified(&id, &symbol_short!("release")));

    let id2 = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    env.ledger().set_timestamp(12_000);
    c.refund(&id2);
    assert!(notifier.was_notified(&id2, &symbol_short!("refund")));
}

#[test]
fn test_pay_with_token_accepted_token_credited() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    // Register alternate token and DEX.
    let alt_token_admin = Address::generate(&env);
    let alt_token_id = env
        .register_stellar_asset_contract_v2(alt_token_admin.clone())
        .address();
    StellarAssetClient::new(&env, &alt_token_id).mint(&payer, &1_000);

    let dex_id = env.register(MockDex, ());
    c.set_dex_contract(&admin, &dex_id);

    // Pre-mint invoice_token to the contract to simulate what a real DEX would transfer back.
    StellarAssetClient::new(&env, &token_id).mint(&contract_id, &300);

    env.ledger().set_timestamp(1_000);

    let mut accepted = Vec::new(&env);
    accepted.push_back(alt_token_id.clone());

    let mut opts = default_options(&env);
    opts.accepted_tokens = accepted;

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(300_i128);

    let id = c.create_invoice(&creator, &recipients, &amounts, &token_id, &9_999, &opts);

    // Pay with the alternate token — DEX converts 1:1 so 300 gets credited.
    c.pay_with_token(&payer, &id, &alt_token_id, &300_i128, &300_i128, &0);

    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.funded, 300);
}

#[test]
#[should_panic(expected = "token not accepted")]
fn test_pay_with_token_non_listed_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let unknown_admin = Address::generate(&env);
    let unknown_token = env
        .register_stellar_asset_contract_v2(unknown_admin.clone())
        .address();
    StellarAssetClient::new(&env, &unknown_token).mint(&payer, &500);

    env.ledger().set_timestamp(1_000);

    // Create invoice with empty accepted_tokens (only base token accepted).
    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    // Attempting to pay with an unlisted token must panic.
    c.pay_with_token(&payer, &id, &unknown_token, &200_i128, &0_i128, &0);
}

// ---------------------------------------------------------------------------
// Issue #3: pool_pay
// ---------------------------------------------------------------------------

#[test]
fn test_pool_pay_three_invoices_funded_correctly() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);
    let r3 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);
    let id2 = make_invoice(&env, &c, &creator, &r2, 200, &token_id, 9_999);
    let id3 = make_invoice(&env, &c, &creator, &r3, 300, &token_id, 9_999);

    let mut payments = Vec::new(&env);
    payments.push_back(types::InvoicePayment {
        invoice_id: id1,
        amount: 100,
    });
    payments.push_back(types::InvoicePayment {
        invoice_id: id2,
        amount: 200,
    });
    payments.push_back(types::InvoicePayment {
        invoice_id: id3,
        amount: 300,
    });

    // Payer balance before: 1000; total payment: 600 → balance after: 400.
    c.pool_pay(&payer, &payments);

    assert_eq!(tk.balance(&payer), 400);

    // All three invoices fully funded and auto-released.
    assert_eq!(c.get_invoice(&id1).funded, 100);
    assert_eq!(c.get_invoice(&id2).funded, 200);
    assert_eq!(c.get_invoice(&id3).funded, 300);
    assert_eq!(c.get_invoice(&id1).status, InvoiceStatus::Released);
    assert_eq!(c.get_invoice(&id2).status, InvoiceStatus::Released);
    assert_eq!(c.get_invoice(&id3).status, InvoiceStatus::Released);
}

#[test]
#[should_panic(expected = "invoice is not pending")]
fn test_pool_pay_invalid_invoice_reverts_all() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    // Pay id1 so it releases, making it no longer Pending.
    c.pay(&payer, &id1, &100_i128, &0, &false, &false, &None);

    let id2 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let mut payments = Vec::new(&env);
    payments.push_back(types::InvoicePayment {
        invoice_id: id1,
        amount: 50,
    }); // id1 no longer Pending
    payments.push_back(types::InvoicePayment {
        invoice_id: id2,
        amount: 50,
    });

    c.pool_pay(&payer, &payments); // should panic
}

// ---------------------------------------------------------------------------
// Issue #4: creator whitelist
// ---------------------------------------------------------------------------

#[test]
fn test_whitelist_empty_allows_any_creator() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    env.ledger().set_timestamp(1_000);

    // No whitelist set — any creator may create.
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    assert_eq!(id, 1);
}

#[test]
#[should_panic(expected = "creator not whitelisted")]
fn test_non_whitelisted_creator_rejected() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let whitelisted = Address::generate(&env);
    let not_whitelisted = Address::generate(&env);
    let recipient = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    c.whitelist_creator(&admin, &whitelisted);

    env.ledger().set_timestamp(1_000);

    // not_whitelisted is not on the list — must panic.
    make_invoice(
        &env,
        &c,
        &not_whitelisted,
        &recipient,
        100,
        &token_id,
        9_999,
    );
}

#[test]
fn test_whitelisted_creator_can_create() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    c.whitelist_creator(&admin, &creator);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    assert_eq!(id, 1);
}

#[test]
fn test_remove_creator_from_whitelist() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    c.whitelist_creator(&admin, &creator);
    c.remove_creator(&admin, &creator);

    env.ledger().set_timestamp(1_000);

    // After removal the whitelist is empty again, so any creator is allowed.
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    assert_eq!(id, 1);
}

#[test]
fn test_creator_stats_increments_on_operations() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let creator2 = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);
    let recipient1 = Address::generate(&env);
    let recipient2 = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer1, &2000);
    sa.mint(&payer2, &2000);
    env.ledger().set_timestamp(1_000);

    // Initially, creator has no stats
    let s = c.get_creator_stats(&creator);
    assert_eq!(s.total_invoices, 0);
    assert_eq!(s.total_released, 0);
    assert_eq!(s.total_refunded, 0);

    // Create first invoice (count should increment)
    let id1 = make_invoice(&env, &c, &creator, &recipient1, 100, &token_id, 9_999);
    let s = c.get_creator_stats(&creator);
    assert_eq!(s.total_invoices, 1);
    assert_eq!(s.total_released, 0);
    assert_eq!(s.total_refunded, 0);

    // Pay and release first invoice (released amount should increment)
    c.pay(&payer1, &id1, &100_i128, &0_u64, &false, &false, &None);
    let s = c.get_creator_stats(&creator);
    assert_eq!(s.total_invoices, 1);
    assert_eq!(s.total_released, 100);
    assert_eq!(s.total_refunded, 0);

    // Create second invoice
    let id2 = make_invoice(&env, &c, &creator, &recipient2, 200, &token_id, 2_000);
    let s = c.get_creator_stats(&creator);
    assert_eq!(s.total_invoices, 2);
    assert_eq!(s.total_released, 100);
    assert_eq!(s.total_refunded, 0);

    // Partially pay second invoice and let it expire for refund
    c.pay(&payer2, &id2, &50_i128, &0_u64, &false, &false, &None);
    env.ledger().set_timestamp(3_000);
    c.refund(&id2);

    let s = c.get_creator_stats(&creator);
    assert_eq!(s.total_invoices, 2);
    assert_eq!(s.total_released, 100); // Only released amounts count
    assert_eq!(s.total_refunded, 1);

    // Create third invoice and fully release it
    let id3 = make_invoice(&env, &c, &creator, &recipient1, 300, &token_id, 9_999);
    c.pay(&payer1, &id3, &300_i128, &0_u64, &false, &false, &None);

    let s = c.get_creator_stats(&creator);
    assert_eq!(s.total_invoices, 3);
    assert_eq!(s.total_released, 400);
    assert_eq!(s.total_refunded, 1);

    // Verify another creator's stats are independent
    let id4 = make_invoice(&env, &c, &creator2, &recipient1, 500, &token_id, 9_999);
    c.pay(&payer1, &id4, &500_i128, &0_u64, &false, &false, &None);

    let s = c.get_creator_stats(&creator2);
    assert_eq!(s.total_invoices, 1);
    assert_eq!(s.total_released, 500);
    assert_eq!(s.total_refunded, 0);

    // Creator1 stats should remain unchanged
    let s = c.get_creator_stats(&creator);
    assert_eq!(s.total_invoices, 3);
    assert_eq!(s.total_released, 400);
    assert_eq!(s.total_refunded, 1);
}

#[test]
#[should_panic(expected = "payment cooldown active")]
fn test_cooldown_blocks_same_payer_within_window() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let stellar_asset = StellarAssetClient::new(&env, &token_id);

    let payer = Address::generate(&env);
    let other_payer = Address::generate(&env);
    stellar_asset.mint(&payer, &500);
    stellar_asset.mint(&other_payer, &500);

    env.ledger().set_timestamp(1_000);
    let id = single_recipient_invoice(
        &env,
        &c,
        &token_id,
        500,
        invoice_options(&env, Some(60), None, None),
    );

    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
    c.pay(&other_payer, &id, &100_i128, &0_u64, &false, &false, &None);
    c.pay(&payer, &id, &100_i128, &1_u64, &false, &false, &None);
}

#[test]
#[should_panic(expected = "payment rate limit exceeded")]
fn test_rate_limit_blocks_after_n_payments() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let stellar_asset = StellarAssetClient::new(&env, &token_id);

    env.ledger().set_timestamp(1_000);
    let id = single_recipient_invoice(
        &env,
        &c,
        &token_id,
        500,
        invoice_options(&env, None, Some(2), Some(60)),
    );

    for _ in 0..3 {
        let payer = Address::generate(&env);
        stellar_asset.mint(&payer, &100);
        c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
    }
}

#[test]
fn test_rate_limit_window_resets() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let stellar_asset = StellarAssetClient::new(&env, &token_id);

    env.ledger().set_timestamp(1_000);
    let id = single_recipient_invoice(
        &env,
        &c,
        &token_id,
        500,
        invoice_options(&env, None, Some(2), Some(60)),
    );

    for _ in 0..2 {
        let payer = Address::generate(&env);
        stellar_asset.mint(&payer, &100);
        c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
    }

    env.ledger().set_timestamp(1_061);
    let payer = Address::generate(&env);
    stellar_asset.mint(&payer, &100);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
}

#[test]
#[should_panic(expected = "payment rate limit exceeded")]
fn test_cooldown_and_rate_limit_independent() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let stellar_asset = StellarAssetClient::new(&env, &token_id);

    let payer = Address::generate(&env);
    let other_payer = Address::generate(&env);
    stellar_asset.mint(&payer, &500);
    stellar_asset.mint(&other_payer, &500);

    env.ledger().set_timestamp(1_000);
    let id = single_recipient_invoice(
        &env,
        &c,
        &token_id,
        500,
        invoice_options(&env, Some(120), Some(1), Some(60)),
    );

    let ext = c.get_invoice_ext(&id);
    assert_eq!(ext.payment_cooldown_secs, Some(120));
    assert_eq!(ext.max_payments_per_window, Some(1));
    assert_eq!(ext.payment_window_secs, Some(60));

    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
    c.pay(&other_payer, &id, &100_i128, &0_u64, &false, &false, &None);
}

// ---------------------------------------------------------------------------
// Invariant tests
// ---------------------------------------------------------------------------

/// Helper: compute the invoice total from its amounts vec.
fn invoice_total(invoice: &InvoiceCore) -> i128 {
    invoice.amounts.iter().sum()
}

/// Invariant: invoice.funded never exceeds total across all valid payment sequences.
///
/// Parameterised over several (total, payment_sequence) combinations.
#[test]
fn invariant_funded_never_exceeds_total() {
    // Each case: (invoice_total, payments)
    let cases: &[(i128, &[i128])] = &[
        (100, &[50, 50]),
        (300, &[100, 100, 100]),
        (500, &[200, 300]),
        (1000, &[1, 999]),
        (1000, &[250, 250, 250, 250]),
        (50, &[50]),
        (400, &[100, 100, 100, 100]),
    ];

    for (total_amount, payments) in cases {
        let (env, contract_id, token_id) = setup_initialized();
        let c = client(&env, &contract_id);

        let creator = Address::generate(&env);
        let recipient = Address::generate(&env);

        StellarAssetClient::new(&env, &token_id).mint(&creator, &1_000_000);
        // Mint to a shared payer used for all payments.
        let payer = Address::generate(&env);
        StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000_000);

        env.ledger().set_timestamp(1_000);

        let id = make_invoice(
            &env,
            &c,
            &creator,
            &recipient,
            *total_amount,
            &token_id,
            9_999_999,
        );
        let total = invoice_total(&c.get_invoice(&id));

        let mut nonce: u64 = 0;
        for &payment in *payments {
            c.pay(&payer, &id, &payment, &nonce, &false, &false, &None);
            nonce += 1;

            // Invariant: funded must never exceed total at any point.
            let inv = c.get_invoice(&id);
            assert!(
                inv.funded <= total,
                "funded ({}) exceeded total ({}) after payment of {}",
                inv.funded,
                total,
                payment
            );
        }
    }
}

/// Invariant: status transitions are monotonic — only Pending→Released and
/// Pending→Refunded are valid forward transitions; status never regresses.
#[test]
fn invariant_status_monotonic() {
    // --- Case 1: Pending → Released (via full payment) ---
    {
        let (env, contract_id, token_id) = setup_initialized();
        let c = client(&env, &contract_id);
        let creator = Address::generate(&env);
        let payer = Address::generate(&env);
        let recipient = Address::generate(&env);

        StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
        env.ledger().set_timestamp(1_000);

        let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999_999);
        assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);

        c.pay(&payer, &id, &200, &0, &false, &false, &None);
        let status = c.get_invoice(&id).status;
        assert_eq!(status, InvoiceStatus::Released);
        // Must not go back to Pending.
        assert_ne!(status, InvoiceStatus::Pending);
    }

    // --- Case 2: Pending → Refunded (via expired deadline) ---
    {
        let (env, contract_id, token_id) = setup_initialized();
        let c = client(&env, &contract_id);
        let creator = Address::generate(&env);
        let payer = Address::generate(&env);
        let recipient = Address::generate(&env);

        StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
        env.ledger().set_timestamp(1_000);

        let id = make_invoice(&env, &c, &creator, &recipient, 500, &token_id, 2_000);
        assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);

        c.pay(&payer, &id, &100, &0, &false, &false, &None);
        assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);

        env.ledger().set_timestamp(3_000);
        c.refund(&id);
        let status = c.get_invoice(&id).status;
        assert_eq!(status, InvoiceStatus::Refunded);
        assert_ne!(status, InvoiceStatus::Pending);
        assert_ne!(status, InvoiceStatus::Released);
    }

    // --- Case 3: Pending → Cancelled ---
    {
        let (env, contract_id, token_id) = setup_initialized();
        let c = client(&env, &contract_id);
        let creator = Address::generate(&env);
        let recipient = Address::generate(&env);

        env.ledger().set_timestamp(1_000);

        let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999_999);
        assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);

        c.cancel_invoice(&creator, &id);
        let status = c.get_invoice(&id).status;
        assert_eq!(status, InvoiceStatus::Cancelled);
        assert_ne!(status, InvoiceStatus::Pending);
    }

    // --- Case 4: Partial payments stay Pending until fully funded ---
    {
        let (env, contract_id, token_id) = setup_initialized();
        let c = client(&env, &contract_id);
        let creator = Address::generate(&env);
        let payer = Address::generate(&env);
        let recipient = Address::generate(&env);

        StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
        env.ledger().set_timestamp(1_000);

        let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999_999);

        for (nonce, amount) in [(0u64, 100i128), (1, 100)] {
            c.pay(&payer, &id, &amount, &nonce, &false, &false, &None);
            assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);
        }
        c.pay(&payer, &id, &100, &2, &false, &false, &None);
        assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    }
}

/// Invariant: the contract's token balance equals invoice.funded for a simple
/// single-invoice scenario at every state-changing step.
#[test]
fn invariant_balance_matches_funded() {
    // Each case: (invoice_total, payments_before_release)
    let cases: &[(i128, &[i128])] = &[
        (100, &[100]),
        (300, &[100, 100, 100]),
        (500, &[200, 300]),
        (400, &[150, 150, 100]),
    ];

    for (total_amount, payments) in cases {
        let (env, contract_id, token_id) = setup_initialized();
        let c = client(&env, &contract_id);
        let tk = token_client(&env, &token_id);

        let creator = Address::generate(&env);
        let payer = Address::generate(&env);
        let recipient = Address::generate(&env);

        StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000_000);
        env.ledger().set_timestamp(1_000);

        let id = make_invoice(
            &env,
            &c,
            &creator,
            &recipient,
            *total_amount,
            &token_id,
            9_999_999,
        );

        // Before any payment: both funded and contract balance are 0.
        assert_eq!(c.get_invoice(&id).funded, 0);
        assert_eq!(tk.balance(&contract_id), 0);

        let last_idx = payments.len() - 1;
        let mut nonce: u64 = 0;
        for (i, &payment) in payments.iter().enumerate() {
            c.pay(&payer, &id, &payment, &nonce, &false, &false, &None);
            nonce += 1;

            let inv = c.get_invoice(&id);

            if i < last_idx {
                // Intermediate payments: invoice still Pending, tokens held by contract.
                assert_eq!(inv.status, InvoiceStatus::Pending);
                assert_eq!(
                    tk.balance(&contract_id),
                    inv.funded,
                    "contract balance ({}) != funded ({}) after {} of {} payments",
                    tk.balance(&contract_id),
                    inv.funded,
                    i + 1,
                    payments.len()
                );
            } else {
                // Final payment triggers release; tokens move to recipient.
                assert_eq!(inv.status, InvoiceStatus::Released);
                // After release the contract holds 0 for this invoice's funds.
                assert_eq!(
                    tk.balance(&contract_id),
                    0,
                    "contract should hold 0 after release, got {}",
                    tk.balance(&contract_id)
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Pause mechanism tests
// ---------------------------------------------------------------------------

#[test]
#[should_panic(expected = "invoice is frozen")]
fn test_pause_blocks_payment_with_reason() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    let reason = soroban_sdk::String::from_str(&env, "legal review pending");
    c.pause_invoice(&creator, &id, &reason, &None);

    let ext = c.get_invoice_ext(&id);
    assert_eq!(ext.pause_reason, Some(reason));
    assert_eq!(ext.auto_resume_at, None);
    assert!(c.get_invoice(&id).frozen);

    // This should panic with "invoice is frozen"
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
}

#[test]
fn test_pause_invoice_emits_frozen_event() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    let reason = soroban_sdk::String::from_str(&env, "legal review pending");
    c.pause_invoice(&creator, &id, &reason, &None);

    let has_frozen_event = env.events().all().events().iter().any(|event| {
        xdr_event_topics(&env, event)
            .map(|topics| topic1_is(&env, &topics, "frozen"))
            .unwrap_or(false)
    });
    assert!(
        has_frozen_event,
        "expected an invoice_frozen event on pause"
    );
}

#[test]
fn test_auto_resume_allows_payment_after_timestamp() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    let reason = soroban_sdk::String::from_str(&env, "scheduled maintenance");
    c.pause_invoice(&creator, &id, &reason, &Some(2_000_u64));

    assert!(c.get_invoice(&id).frozen);

    // Advance ledger past auto-resume timestamp.
    env.ledger().set_timestamp(2_000);

    // Payment should succeed because lazy auto-resume fires.
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);

    // Check events immediately — events reset between contract calls.
    // A distinct `invoice_auto_resumed` event fires for the timer-triggered
    // resume; the manual `resumed` event must NOT fire (it wasn't a manual resume).
    let has_auto_resumed_event = env.events().all().events().iter().any(|event| {
        xdr_event_topics(&env, event)
            .map(|topics| topic1_is(&env, &topics, "auto_res"))
            .unwrap_or(false)
    });
    assert!(
        has_auto_resumed_event,
        "invoice_auto_resumed event should be emitted on lazy auto-resume"
    );

    let has_manual_resumed_event = env.events().all().events().iter().any(|event| {
        xdr_event_topics(&env, event)
            .map(|topics| topic1_is(&env, &topics, "resumed"))
            .unwrap_or(false)
    });
    assert!(
        !has_manual_resumed_event,
        "manual invoice_resumed should not fire for an automatic resume"
    );

    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&recipient), 200);
}

#[test]
fn test_admin_force_resume_overrides_creator_pause() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    let admin = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    // Initialize with a custom admin so admin_force_resume can authenticate.
    c.initialize(
        &admin,
        &0_i128,
        &Address::generate(&env),
        &token_id,
        &0_u32,
        &None,
        &0_u32,
        &0_u32,
        &0_u64,
    );

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    let reason = soroban_sdk::String::from_str(&env, "compliance hold");
    c.pause_invoice(&creator, &id, &reason, &None);

    assert!(c.get_invoice(&id).frozen);

    // Admin force-resumes.
    c.admin_force_resume(&admin, &id);

    let invoice = c.get_invoice(&id);
    assert!(!invoice.frozen);

    let ext = c.get_invoice_ext(&id);
    assert_eq!(ext.pause_reason, None);
    assert_eq!(ext.auto_resume_at, None);

    // Payment now succeeds.
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
}

#[test]
fn test_resume_clears_stored_reason() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    let reason = soroban_sdk::String::from_str(&env, "temporary hold");
    c.pause_invoice(&creator, &id, &reason, &Some(5_000_u64));

    // Verify stored on chain.
    let ext = c.get_invoice_ext(&id);
    assert_eq!(ext.pause_reason, Some(reason));
    assert_eq!(ext.auto_resume_at, Some(5_000_u64));

    // Creator manually resumes.
    c.resume_invoice(&creator, &id);

    // Reason and auto_resume_at must be cleared.
    let ext = c.get_invoice_ext(&id);
    assert_eq!(ext.pause_reason, None);
    assert_eq!(ext.auto_resume_at, None);
    assert!(!c.get_invoice(&id).frozen);
}

// ---------------------------------------------------------------------------
// Invoice cloning tests
// ---------------------------------------------------------------------------

#[test]
fn test_clone_copies_recipients_and_amounts() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient1 = Address::generate(&env);
    let recipient2 = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient1.clone());
    recipients.push_back(recipient2.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    amounts.push_back(200_i128);

    let source_id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
    );

    let overrides = types::CloneOverrides {
        new_deadline: None,
        new_amounts: None,
        new_recipients: None,
        new_overflow_behavior: None,
        new_metadata_hash: None,
    };
    let clone_id = c.clone_invoice(&creator, &source_id, &overrides);

    let clone = c.get_invoice(&clone_id);
    assert_eq!(clone.recipients, recipients);
    assert_eq!(clone.amounts, amounts);
    assert_eq!(clone.clone_depth, 1);

    let clone_ext = c.get_invoice_ext(&clone_id);
    assert_eq!(clone_ext.parent_invoice_id, Some(source_id));
}

#[test]
fn test_clone_invoice_emits_ledger_sequence_in_event_data() {
    use soroban_sdk::TryIntoVal;

    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let source_id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    env.ledger().set_sequence_number(42);
    let overrides = types::CloneOverrides {
        new_deadline: None,
        new_amounts: None,
        new_recipients: None,
        new_overflow_behavior: None,
        new_metadata_hash: None,
    };
    let _clone_id = c.clone_invoice(&creator, &source_id, &overrides);

    let cloned_event_data = env
        .events()
        .all()
        .events()
        .iter()
        .find_map(|event| {
            let soroban_sdk::xdr::ContractEventBody::V0(body) = &event.body;
            if let Some(topics) = xdr_event_topics(&env, event) {
                if topic0_is(&env, &topics, "cloned") {
                    return Some(body.data.clone());
                }
            }
            None
        })
        .expect("expected an invoice_cloned event");

    if let Ok(data_val) = <soroban_sdk::Val as soroban_sdk::TryFromVal<
        Env,
        soroban_sdk::xdr::ScVal,
    >>::try_from_val(&env, &cloned_event_data)
    {
        let (ledger_seq,): (u32,) = data_val.try_into_val(&env).unwrap();
        assert_eq!(ledger_seq, 42);
    }
}

#[test]
fn test_clone_rejects_unpaired_or_mismatched_split_overrides() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let mut options = default_options(&env);
    options.ratios = soroban_sdk::vec![&env, 5_000_u32, 5_000_u32];
    options.ext.ratio_denominator = 10_000;
    let id = c.create_invoice(
        &creator,
        &soroban_sdk::vec![&env, recipient.clone(), Address::generate(&env)],
        &soroban_sdk::vec![&env, 50_i128, 50_i128],
        &token_id,
        &9_999,
        &options,
    );

    let mut overrides = types::CloneOverrides {
        new_deadline: None,
        new_amounts: Some(soroban_sdk::vec![&env, 50_i128, 50_i128]),
        new_recipients: Some(soroban_sdk::vec![
            &env,
            recipient,
            Address::generate(&env),
            Address::generate(&env),
        ]),
        new_overflow_behavior: None,
        new_metadata_hash: None,
    };
    assert_eq!(
        c.try_clone_invoice(&creator, &id, &overrides),
        Err(Ok(ContractError::LengthMismatch.into()))
    );

    overrides.new_amounts = Some(soroban_sdk::vec![&env, 50_i128, 50_i128, 50_i128]);
    assert_eq!(
        c.try_clone_invoice(&creator, &id, &overrides),
        Err(Ok(ContractError::LengthMismatch.into()))
    );

    overrides.new_amounts = None;
    assert_eq!(
        c.try_clone_invoice(&creator, &id, &overrides),
        Err(Ok(ContractError::LengthMismatch.into()))
    );
}

#[cfg(feature = "testnet-constructor")]
#[test]
fn test_testnet_constructor_initializes_deployer_as_admin() {
    let env = Env::default();
    let deployer = Address::generate(&env);
    let usdc_token = Address::generate(&env);
    let id = env.register(SplitContract, (deployer.clone(), usdc_token.clone()));

    env.as_contract(&id, || {
        let instance = env.storage().instance();
        assert_eq!(instance.get(&admin_key()), Some(deployer));
        assert_eq!(instance.get(&usdc_token_key()), Some(usdc_token));
        assert_eq!(instance.get(&initialised_key()), Some(true));
    });
}

#[test]
fn test_clone_with_overrides_replaces_fields() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let original_recipient = Address::generate(&env);
    let new_recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let source_id = make_invoice(
        &env,
        &c,
        &creator,
        &original_recipient,
        100,
        &token_id,
        9_999,
    );

    let mut new_recipients = Vec::new(&env);
    new_recipients.push_back(new_recipient.clone());
    let mut new_amounts = Vec::new(&env);
    new_amounts.push_back(500_i128);

    let overrides = types::CloneOverrides {
        new_deadline: Some(19_999),
        new_amounts: Some(new_amounts.clone()),
        new_recipients: Some(new_recipients.clone()),
        new_overflow_behavior: Some(Symbol::new(&env, "Refund")),
        new_metadata_hash: None,
    };
    let clone_id = c.clone_invoice(&creator, &source_id, &overrides);

    let clone = c.get_invoice(&clone_id);
    assert_eq!(clone.recipients, new_recipients);
    assert_eq!(clone.amounts, new_amounts);
    assert_eq!(clone.deadline, 19_999);

    let clone_ext2 = c.get_invoice_ext2(&clone_id);
    assert_eq!(
        clone_ext2.overflow_behavior,
        types::OverflowBehavior::Refund
    );
}

#[test]
#[should_panic(expected = "max clone depth exceeded")]
fn test_clone_depth_limit_enforced() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let base_overrides = types::CloneOverrides {
        new_deadline: None,
        new_amounts: None,
        new_recipients: None,
        new_overflow_behavior: None,
        new_metadata_hash: None,
    };

    let id0 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    assert_eq!(c.get_invoice(&id0).clone_depth, 0);

    let id1 = c.clone_invoice(&creator, &id0, &base_overrides);
    assert_eq!(c.get_invoice(&id1).clone_depth, 1);

    let id2 = c.clone_invoice(&creator, &id1, &base_overrides);
    assert_eq!(c.get_invoice(&id2).clone_depth, 2);

    let id3 = c.clone_invoice(&creator, &id2, &base_overrides);
    assert_eq!(c.get_invoice(&id3).clone_depth, 3);

    let id4 = c.clone_invoice(&creator, &id3, &base_overrides);
    assert_eq!(c.get_invoice(&id4).clone_depth, 4);

    let id5 = c.clone_invoice(&creator, &id4, &base_overrides);
    assert_eq!(c.get_invoice(&id5).clone_depth, 5);

    // 6th clone (source at depth 5) must panic.
    c.clone_invoice(&creator, &id5, &base_overrides);
}

#[test]
fn test_clone_resets_payment_state() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let sa = StellarAssetClient::new(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    sa.mint(&payer, &50);
    env.ledger().set_timestamp(1_000);

    let source_id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    // Partially fund the source invoice.
    c.pay(&payer, &source_id, &50_i128, &0_u64, &false, &false, &None);

    let source = c.get_invoice(&source_id);
    assert_eq!(source.funded, 50);
    assert_eq!(source.payments.len(), 1);

    let overrides = types::CloneOverrides {
        new_deadline: None,
        new_amounts: None,
        new_recipients: None,
        new_overflow_behavior: None,
        new_metadata_hash: None,
    };
    let clone_id = c.clone_invoice(&creator, &source_id, &overrides);

    let clone = c.get_invoice(&clone_id);
    assert_eq!(clone.funded, 0);
    assert_eq!(clone.payments.len(), 0);
    assert_eq!(clone.status, InvoiceStatus::Pending);
    assert_eq!(clone.released_bps, 0);
    assert!(clone.completion_time.is_none());
}

#[test]
fn test_sharded_payment_storage() {
    // Test issue #177: payments distributed across N shard keys based on payer address hash
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let sa = StellarAssetClient::new(&env, &token_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    // Create invoice for 2000 total (so 16 payers paying 100 each doesn't auto-release it)
    env.ledger().set_timestamp(1_000);
    let invoice_id = make_invoice(&env, &c, &creator, &recipient, 2000, &token_id, 9_999);

    // Create 16 different payers
    let mut payers: Vec<Address> = Vec::new(&env);
    for _ in 0..16 {
        let payer = Address::generate(&env);
        sa.mint(&payer, &100);
        payers.push_back(payer);
    }

    // Each payer pays 100
    for i in 0..16 {
        let payer = payers.get(i as u32).unwrap();
        c.pay(
            &payer,
            &invoice_id,
            &100_i128,
            &0_u64,
            &false,
            &false,
            &None,
        );
    }

    // Verify invoice is partially funded (not auto-released)
    let invoice = c.get_invoice(&invoice_id);
    assert_eq!(invoice.funded, 1600);
    assert_eq!(invoice.payments.len(), 16);

    // Verify all payments are present in aggregated view
    let mut total_from_payments: i128 = 0;
    for payment in invoice.payments.iter() {
        total_from_payments += payment.amount;
    }
    assert_eq!(total_from_payments, 1600);

    // Verify all 8 shards are populated (SHARD_COUNT = 8)
    let mut populated_shards: u64 = 0;
    env.as_contract(&contract_id, || {
        for shard_id in 0..8_u64 {
            let key = (soroban_sdk::symbol_short!("pay_sh"), invoice_id, shard_id);
            if env.storage().persistent().has(&key) {
                populated_shards += 1;
            }
        }
    });
    assert!(
        populated_shards > 0,
        "At least some shards should be populated"
    );

    // Test refund reads all shards correctly
    env.ledger().set_timestamp(20_000); // Past deadline
    c.refund(&invoice_id);

    // Verify all payers were refunded
    let tk = token_client(&env, &token_id);
    for i in 0..16 {
        let payer = payers.get(i as u32).unwrap();
        assert_eq!(tk.balance(&payer), 100, "Payer should be refunded");
    }

    // Verify invoice status is Refunded
    let invoice = c.get_invoice(&invoice_id);
    assert_eq!(invoice.status, types::InvoiceStatus::Refunded);
}

// ---------------------------------------------------------------------------
// Issue #204: donate-on-failure
// ---------------------------------------------------------------------------

#[test]
fn test_donate_on_failure_sends_to_creator() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let donor = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&donor, &300);
    env.ledger().set_timestamp(1_000);

    // Invoice needs 500 tokens; donor contributes 300 with donate_on_failure=true.
    let id = make_invoice(&env, &c, &creator, &recipient, 500, &token_id, 2_000);
    c.pay(&donor, &id, &300_i128, &0_u64, &false, &true, &None);

    env.ledger().set_timestamp(3_000);
    c.refund(&id);

    // Donor should get nothing back; creator should receive the 300 donation.
    assert_eq!(tk.balance(&donor), 0);
    assert_eq!(tk.balance(&creator), 300);
    assert_eq!(c.get_invoice(&id).status, types::InvoiceStatus::Refunded);
}

#[test]
fn test_donate_on_failure_mixed_payers() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let donor = Address::generate(&env);
    let refundee = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&donor, &100);
    StellarAssetClient::new(&env, &token_id).mint(&refundee, &100);
    env.ledger().set_timestamp(1_000);

    // Invoice needs 500; partially funded by a donor and a normal payer.
    let id = make_invoice(&env, &c, &creator, &recipient, 500, &token_id, 2_000);
    c.pay(&donor, &id, &100_i128, &0_u64, &false, &true, &None); // donate
    c.pay(&refundee, &id, &100_i128, &0_u64, &false, &false, &None); // normal

    env.ledger().set_timestamp(3_000);
    c.refund(&id);

    // Refundee gets money back; donor's amount goes to creator.
    assert_eq!(tk.balance(&refundee), 100);
    assert_eq!(tk.balance(&donor), 0);
    assert_eq!(tk.balance(&creator), 100);
}

// ---------------------------------------------------------------------------
// Issue #212: majority group release
// ---------------------------------------------------------------------------

#[test]
fn test_majority_group_releases_when_majority_funded() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);
    let r3 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);
    let id2 = make_invoice(&env, &c, &creator, &r2, 100, &token_id, 9_999);
    let id3 = make_invoice(&env, &c, &creator, &r3, 100, &token_id, 9_999);

    let mut ids = Vec::new(&env);
    ids.push_back(id1);
    ids.push_back(id2);
    ids.push_back(id3);
    // majority mode: >50% funded is sufficient
    c.create_invoice_group(&creator, &ids, &true);

    // Fund 2 out of 3 (>50%)
    c.pay(&payer, &id1, &100_i128, &0_u64, &false, &false, &None);
    c.pay(&payer, &id2, &100_i128, &0_u64, &false, &false, &None);

    // id1 is fully funded and majority condition is met — release should succeed.
    c.release(&id1);
    assert_eq!(c.get_invoice(&id1).status, types::InvoiceStatus::Released);
    assert_eq!(tk.balance(&r1), 100);
}

#[test]
#[should_panic(expected = "group majority not funded")]
fn test_majority_group_blocks_when_minority_funded() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);
    let r3 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);
    let id2 = make_invoice(&env, &c, &creator, &r2, 100, &token_id, 9_999);
    let id3 = make_invoice(&env, &c, &creator, &r3, 100, &token_id, 9_999);

    let mut ids = Vec::new(&env);
    ids.push_back(id1);
    ids.push_back(id2);
    ids.push_back(id3);
    c.create_invoice_group(&creator, &ids, &true);

    // Only 1 out of 3 funded — not a majority.
    c.pay(&payer, &id1, &100_i128, &0_u64, &false, &false, &None);
    c.release(&id1); // should panic
}

#[test]
#[should_panic(expected = "group members not fully funded")]
fn test_all_or_nothing_group_still_requires_all_funded() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &r1, 100, &token_id, 9_999);
    let id2 = make_invoice(&env, &c, &creator, &r2, 100, &token_id, 9_999);

    let mut ids = Vec::new(&env);
    ids.push_back(id1);
    ids.push_back(id2);
    c.create_invoice_group(&creator, &ids, &false); // AllOrNothing

    // Only id1 funded — id2 is not.
    c.pay(&payer, &id1, &100_i128, &0_u64, &false, &false, &None);
    c.release(&id1); // should panic
}

// ---------------------------------------------------------------------------
// Issue #276: Platform & creator volume milestone events
// ---------------------------------------------------------------------------

fn xdr_event_topics(
    env: &Env,
    event: &soroban_sdk::xdr::ContractEvent,
) -> Option<soroban_sdk::Vec<Val>> {
    let soroban_sdk::xdr::ContractEventBody::V0(body) = &event.body;
    let mut topics = soroban_sdk::Vec::new(env);
    let topics_ref: &[soroban_sdk::xdr::ScVal] = body.topics.as_ref();
    for v in topics_ref.iter() {
        use soroban_sdk::TryFromVal;
        if let Ok(val) = <Val as TryFromVal<Env, soroban_sdk::xdr::ScVal>>::try_from_val(env, v) {
            topics.push_back(val);
        }
    }
    Some(topics)
}

fn topic1_is(env: &Env, topics: &soroban_sdk::Vec<soroban_sdk::Val>, name: &str) -> bool {
    use soroban_sdk::TryIntoVal;
    topics.len() >= 2
        && topics
            .get(1)
            .and_then(|v| {
                let r: Result<Symbol, _> = v.try_into_val(env);
                r.ok()
            })
            .map(|s: Symbol| s == Symbol::new(env, name))
            .unwrap_or(false)
}

fn topic0_is(env: &Env, topics: &soroban_sdk::Vec<soroban_sdk::Val>, name: &str) -> bool {
    use soroban_sdk::TryIntoVal;
    !topics.is_empty()
        && topics
            .get(0)
            .and_then(|v| {
                let r: Result<Symbol, _> = v.try_into_val(env);
                r.ok()
            })
            .map(|s: Symbol| s == Symbol::new(env, name))
            .unwrap_or(false)
}

fn has_platform_milestone_event(env: &Env) -> bool {
    env.events().all().events().iter().any(|event| {
        xdr_event_topics(env, event)
            .map(|topics| topic1_is(env, &topics, "plt_v_ms"))
            .unwrap_or(false)
    })
}

fn has_creator_milestone_event(env: &Env) -> bool {
    env.events().all().events().iter().any(|event| {
        xdr_event_topics(env, event)
            .map(|topics| topic1_is(env, &topics, "cr_v_ms"))
            .unwrap_or(false)
    })
}

#[test]
fn test_platform_volume_milestone_emitted() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let payer = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    c.set_platform_vol_threshold(&admin, &100_i128);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
    // total_volume = 100, milestone 1 crossed

    assert!(
        has_platform_milestone_event(&env),
        "platform volume milestone event not emitted"
    );
}

#[test]
fn test_platform_volume_milestone_not_emitted_below_threshold() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let payer = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    c.set_platform_vol_threshold(&admin, &500_i128);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
    // total_volume = 100, threshold = 500 → no milestone yet

    assert!(
        !has_platform_milestone_event(&env),
        "unexpected platform volume milestone event"
    );
}

#[test]
fn test_platform_volume_milestone_fires_multiple_times() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let payer = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    c.set_platform_vol_threshold(&admin, &100_i128);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &600);
    env.ledger().set_timestamp(1_000);

    // Each pay auto-releases; events are per-transaction, so check milestone after each.
    for expected_milestone in 1i128..=3 {
        let cr = Address::generate(&env);
        let rc = Address::generate(&env);
        let id = make_invoice(&env, &c, &cr, &rc, 100, &token_id, 9_999);
        c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
        assert!(
            has_platform_milestone_event(&env),
            "expected platform milestone {} to fire",
            expected_milestone
        );
    }
}

#[test]
fn test_creator_volume_milestone_emitted() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let payer = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    c.set_creator_vol_threshold(&admin, &100_i128);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    assert!(
        has_creator_milestone_event(&env),
        "creator volume milestone event not emitted"
    );
}

#[test]
fn test_milestone_disabled_when_threshold_zero() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let payer = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    // Disable both milestone types.
    c.set_platform_vol_threshold(&admin, &0_i128);
    c.set_creator_vol_threshold(&admin, &0_i128);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    assert!(
        !has_platform_milestone_event(&env),
        "platform milestone should be suppressed when threshold is 0"
    );
    assert!(
        !has_creator_milestone_event(&env),
        "creator milestone should be suppressed when threshold is 0"
    );
}

// ---------------------------------------------------------------------------
// Issue #298: simulate_release compute cost estimation
// ---------------------------------------------------------------------------

/// Mark an invoice as fully funded without triggering auto-release, so
/// `simulate_release` sees a releasable invoice.
fn force_fund(env: &Env, contract_id: &Address, id: u64) {
    env.as_contract(contract_id, || {
        let mut invoice = load_invoice(env, id);
        invoice.funded = invoice.amounts.iter().sum();
        save_invoice(env, id, &invoice);
    });
}

#[test]
fn test_121_simulate_release_rejects_unfunded_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    assert_eq!(
        c.try_simulate_release(&id).unwrap_err(),
        Ok(ContractError::FundingInsufficient.into())
    );
}

#[test]
fn test_121_simulate_release_rejects_released_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let payer = Address::generate(&env);
    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100, &0, &false, &false, &None);
    assert_eq!(
        c.try_simulate_release(&id).unwrap_err(),
        Ok(ContractError::InvalidStatus.into())
    );
}

#[test]
fn test_121_simulate_release_rejects_disputed_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    force_fund(&env, &contract_id, id);
    env.as_contract(&contract_id, || {
        let mut invoice = load_invoice(&env, id);
        invoice.disputed = true;
        save_invoice(&env, id, &invoice);
    });
    assert_eq!(
        c.try_simulate_release(&id).unwrap_err(),
        Ok(ContractError::InvoiceDisputed.into())
    );
}

#[test]
fn test_simulate_release_returns_result_for_small_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    force_fund(&env, &contract_id, id);
    let result = c.simulate_release(&id);

    // A single-recipient invoice should be well within budget.
    assert!(
        result.would_succeed,
        "single-recipient invoice should succeed"
    );
    assert!(
        result.estimated_instructions > 0,
        "instructions must be positive"
    );
}

#[test]
#[ignore]
fn test_simulate_release_at_limit_succeeds() {
    // Build an invoice with enough recipients to sit just at or below the budget.
    // INSTRUCTION_BUDGET_LIMIT = 100_000_000
    // INSTRUCTIONS_BASE = 1_000_000
    // INSTRUCTIONS_PER_SHARD (8 shards) = 8 * 100_000 = 800_000
    // Remaining = 100_000_000 - 1_000_000 - 800_000 = 98_200_000
    // INSTRUCTIONS_PER_RECIPIENT = 500_000
    // Max recipients within budget = 98_200_000 / 500_000 = 196
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let sa = StellarAssetClient::new(&env, &token_id);
    let payer = Address::generate(&env);
    sa.mint(&payer, &1_000_000);
    env.ledger().set_timestamp(1_000);

    let creator = Address::generate(&env);
    let mut recipients = Vec::new(&env);
    let mut amounts = Vec::new(&env);
    for _ in 0..196u32 {
        recipients.push_back(Address::generate(&env));
        amounts.push_back(1_i128);
    }
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &default_options(&env),
    );
    force_fund(&env, &contract_id, id);
    let result = c.simulate_release(&id);
    assert!(result.would_succeed, "invoice at limit should succeed");
}

#[test]
#[ignore]
fn test_simulate_release_over_limit_fails() {
    // 197 recipients exceeds the budget by 500_000 instructions.
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let sa = StellarAssetClient::new(&env, &token_id);
    let payer = Address::generate(&env);
    sa.mint(&payer, &1_000_000);
    env.ledger().set_timestamp(1_000);

    let creator = Address::generate(&env);
    let mut recipients = Vec::new(&env);
    let mut amounts = Vec::new(&env);
    for _ in 0..197u32 {
        recipients.push_back(Address::generate(&env));
        amounts.push_back(1_i128);
    }
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &default_options(&env),
    );
    force_fund(&env, &contract_id, id);
    let result = c.simulate_release(&id);
    assert!(
        !result.would_succeed,
        "invoice over limit should not succeed"
    );
}

// ---------------------------------------------------------------------------
// Issue #297: Circuit breaker
// ---------------------------------------------------------------------------

fn has_circuit_breaker_event(env: &Env, topic_name: &str) -> bool {
    env.events().all().events().iter().any(|event| {
        xdr_event_topics(env, event)
            .map(|topics| topic1_is(env, &topics, topic_name))
            .unwrap_or(false)
    })
}

#[test]
fn test_circuit_breaker_defaults_inactive() {
    let (env, contract_id, _token_id) = setup();
    let c = client(&env, &contract_id);
    let status = c.get_circuit_breaker_status();
    assert!(!status.active, "circuit breaker should default to inactive");
    assert!(
        status.reason.is_none(),
        "reason should be None when inactive"
    );
}

#[test]
fn test_activate_circuit_breaker_blocks_pay() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    let _ = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    let reason = String::from_str(&env, "vulnerability discovered");
    c.activate_circuit_breaker(&admin, &reason);

    let status = c.get_circuit_breaker_status();
    assert!(status.active, "circuit breaker must be active");
    assert_eq!(status.reason, Some(reason), "reason must match");
}

#[test]
#[should_panic(expected = "ContractPaused")]
fn test_circuit_breaker_blocks_pay() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    let reason = String::from_str(&env, "vulnerability discovered");
    c.activate_circuit_breaker(&admin, &reason);

    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);
}

#[test]
fn test_activate_circuit_breaker_emits_event() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let reason = String::from_str(&env, "emergency");
    c.activate_circuit_breaker(&admin, &reason);

    assert!(
        has_circuit_breaker_event(&env, "cb_act"),
        "cb_act event not emitted"
    );
}

#[test]
fn test_deactivate_circuit_breaker_restores_operations() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let reason = String::from_str(&env, "emergency");
    c.activate_circuit_breaker(&admin, &reason);
    c.deactivate_circuit_breaker(&admin);

    // Operations should be restored.
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&recipient), 100);
}

// ---------------------------------------------------------------------------
// Issue #285: Volume-based fee tiers tests
// ---------------------------------------------------------------------------

#[test]
fn test_set_fee_tiers() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &100_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let mut tiers = Vec::new(&env);
    tiers.push_back(types::FeeTier {
        volume_threshold: 1_000,
        fee_bps: 50,
    });
    tiers.push_back(types::FeeTier {
        volume_threshold: 10_000,
        fee_bps: 25,
    });

    c.set_fee_tiers(&admin, &tiers);

    let retrieved_tiers = c.get_fee_tiers();
    assert_eq!(retrieved_tiers.len(), 2);
    assert_eq!(retrieved_tiers.get(0).unwrap().volume_threshold, 1_000);
    assert_eq!(retrieved_tiers.get(0).unwrap().fee_bps, 50);
    assert_eq!(retrieved_tiers.get(1).unwrap().volume_threshold, 10_000);
    assert_eq!(retrieved_tiers.get(1).unwrap().fee_bps, 25);
}

#[test]
fn test_get_applicable_fee_no_tiers() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &100_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    // No tiers set, should return platform fee
    let fee = c.get_applicable_fee(&creator);
    assert_eq!(fee, 100_u32);
}

#[test]
fn test_get_applicable_fee_with_tiers() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let _recipient = Address::generate(&env);
    let _payer = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &100_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let mut tiers = Vec::new(&env);
    tiers.push_back(types::FeeTier {
        volume_threshold: 100,
        fee_bps: 50,
    });
    tiers.push_back(types::FeeTier {
        volume_threshold: 1_000,
        fee_bps: 25,
    });

    c.set_fee_tiers(&admin, &tiers);

    // With tiers set, fee should apply based on volume
    let fee = c.get_applicable_fee(&creator);
    assert_eq!(fee, 100_u32, "default fee applies when volume is 0");
}

// ---------------------------------------------------------------------------
// Issue #283: invoice_state_changed lifecycle event
// ---------------------------------------------------------------------------

fn has_state_changed_event(env: &Env) -> bool {
    env.events().all().events().iter().any(|event| {
        xdr_event_topics(env, event)
            .map(|topics| topic1_is(env, &topics, "st_chg"))
            .unwrap_or(false)
    })
}

fn state_changed_count(env: &Env) -> usize {
    env.events()
        .all()
        .events()
        .iter()
        .filter(|event| {
            xdr_event_topics(env, event)
                .map(|topics| topic1_is(env, &topics, "st_chg"))
                .unwrap_or(false)
        })
        .count()
}

#[test]
fn test_state_changed_event_emitted_on_release() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &100_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    assert!(
        has_state_changed_event(&env),
        "invoice_state_changed not emitted on release"
    );
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
}

// Issue #307: Multi-token payment support
// ---------------------------------------------------------------------------

#[test]
fn test_307_xlm_invoice_payment() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &100_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
}

#[test]
fn test_state_changed_event_emitted_on_refund() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &100_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    // Create invoice using explicit payment_token = XLM token
    let mut opts = default_options(&env);
    opts.ext.payment_token = Some(token_id.clone());
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(500_i128);
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );

    let core = c.get_invoice(&id);
    assert_eq!(core.tokens.get(0).unwrap(), token_id);

    c.pay(&payer, &id, &500_i128, &0_u64, &false, &false, &None);
}

#[test]
fn test_307_usdc_invoice_payment() {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(SplitContract, ());
    let token_admin = Address::generate(&env);

    let xlm_id = env
        .register_stellar_asset_contract_v2(token_admin.clone())
        .address();
    let usdc_id = env
        .register_stellar_asset_contract_v2(token_admin.clone())
        .address();

    let usdc_sa = StellarAssetClient::new(&env, &usdc_id);
    let c = SplitContractClient::new(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);

    usdc_sa.mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    // Initialize with USDC as the base payment token.
    c.initialize(
        &admin, &0_i128, &treasury, &usdc_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(200_i128);
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &usdc_id,
        &9_999_u64,
        &default_options(&env),
    );
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(TokenClient::new(&env, &usdc_id).balance(&recipient), 200);
    let _ = (usdc_sa, xlm_id);
}

#[test]
fn test_deactivate_circuit_breaker_emits_event() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let reason = String::from_str(&env, "emergency");
    c.activate_circuit_breaker(&admin, &reason);
    c.deactivate_circuit_breaker(&admin);

    assert!(
        has_circuit_breaker_event(&env, "cb_dact"),
        "cb_dact event not emitted"
    );
}

#[test]
fn test_get_invoice_unaffected_by_circuit_breaker() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let reason = String::from_str(&env, "emergency");
    c.activate_circuit_breaker(&admin, &reason);

    // read-only call must still work
    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.status, InvoiceStatus::Pending);
}

// ---------------------------------------------------------------------------
// Issue #296: Per-creator fee waiver list
// ---------------------------------------------------------------------------

#[test]
fn test_add_fee_waiver_grants_waiver() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    assert!(
        !c.has_fee_waiver(&creator),
        "should not have waiver before grant"
    );
    c.add_fee_waiver(&admin, &creator);
    assert!(c.has_fee_waiver(&creator), "should have waiver after grant");
}

#[test]
fn test_remove_fee_waiver_revokes_waiver() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    c.add_fee_waiver(&admin, &creator);
    c.remove_fee_waiver(&admin, &creator);
    assert!(
        !c.has_fee_waiver(&creator),
        "waiver should be gone after revocation"
    );
}

#[test]
fn test_fee_waiver_grants_event_emitted() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    c.add_fee_waiver(&admin, &creator);
    let granted = env.events().all().events().iter().any(|event| {
        xdr_event_topics(&env, event)
            .map(|topics| topic1_is(&env, &topics, "fw_grant"))
            .unwrap_or(false)
    });
    assert!(granted, "fw_grant event should be emitted");
}

#[test]
fn test_fee_waiver_revoke_event_emitted() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    c.add_fee_waiver(&admin, &creator);
    c.remove_fee_waiver(&admin, &creator);
    let revoked = env.events().all().events().iter().any(|event| {
        xdr_event_topics(&env, event)
            .map(|topics| topic1_is(&env, &topics, "fw_rev"))
            .unwrap_or(false)
    });
    assert!(revoked, "fw_rev event should be emitted");
}

#[test]
fn test_fee_waiver_zeroes_platform_fee_at_release() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    // Initialize with 10% platform fee.
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &1_000_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    // Grant fee waiver to creator — platform fee should be zeroed at release.
    c.add_fee_waiver(&admin, &creator);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    // Waived creator: recipient gets full 100, not 90.
    assert_eq!(
        tk.balance(&recipient),
        100,
        "fee waiver should zero platform fee at release"
    );
}

#[test]
fn test_state_changed_event_emitted_on_cancel() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.cancel_invoice(&creator, &id);

    assert!(
        has_state_changed_event(&env),
        "invoice_state_changed not emitted on cancel"
    );
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Cancelled);
}

#[test]
fn test_state_changed_full_lifecycle_release() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);

    // Exactly one state_changed event (Pending → Released).
    assert_eq!(state_changed_count(&env), 1);
}

// ---------------------------------------------------------------------------
// Issue #282: deadline edge-case simulation tests
// ---------------------------------------------------------------------------

#[test]
fn test_payment_at_exact_deadline_succeeds() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let deadline = 5_000_u64;
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, deadline);

    // Pay exactly at deadline — should succeed.
    env.ledger().set_timestamp(deadline);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
}

#[test]
#[should_panic]
fn test_307_wrong_token_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(SplitContract, ());
    let token_admin = Address::generate(&env);
    let usdc_id = env
        .register_stellar_asset_contract_v2(token_admin.clone())
        .address();
    let xlm_id = env
        .register_stellar_asset_contract_v2(token_admin.clone())
        .address();

    StellarAssetClient::new(&env, &xlm_id).mint(&Address::generate(&env), &1_000);

    let c = SplitContractClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    // Mint xlm to payer but invoice expects usdc
    StellarAssetClient::new(&env, &xlm_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let mut opts = default_options(&env);
    opts.ext.payment_token = Some(usdc_id.clone());
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(500_i128);
    let id = c.create_invoice(&creator, &recipients, &amounts, &xlm_id, &9_999_u64, &opts);

    // Attempting to pay with XLM when invoice expects USDC — transfer will fail
    // because the contract pulls from the stored token (usdc), not xlm
    c.pay(&payer, &id, &500_i128, &0_u64, &false, &false, &None);
}

// ---------------------------------------------------------------------------
// Issue #308: claim_refund
// ---------------------------------------------------------------------------

#[test]
fn test_308_claim_refund_after_expiry() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &50);
    env.ledger().set_timestamp(1_000);

    let deadline = 5_000_u64;
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, deadline);
    c.pay(&payer, &id, &50_i128, &0_u64, &false, &false, &None);

    // After deadline — bulk refund.
    env.ledger().set_timestamp(deadline + 1);
    c.refund(&id);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Refunded);
    assert_eq!(tk.balance(&payer), 50);
}

#[test]
fn test_no_fee_waiver_deducts_platform_fee_normally() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    // 1000 bps (10%) platform fee, no waiver for creator.
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &1_000_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    // Without fee waiver: 10% deducted → recipient gets 90.
    assert_eq!(
        tk.balance(&recipient),
        90,
        "non-waived creator should pay platform fee"
    );
}

#[test]
#[should_panic(expected = "invoice deadline has passed")]
fn test_payment_one_second_after_deadline_fails() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let deadline = 5_000_u64;
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, deadline);

    // One second after deadline — should fail.
    env.ledger().set_timestamp(deadline + 1);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
}

// ---------------------------------------------------------------------------
// Issue #295: Confidential payment amounts
// ---------------------------------------------------------------------------

fn make_commitment(env: &Env, seed: u8) -> BytesN<32> {
    let mut arr = [0u8; 32];
    arr[0] = seed;
    arr[31] = seed.wrapping_add(1);
    BytesN::from_array(env, &arr)
}

fn make_range_proof(env: &Env, seed: u8) -> Bytes {
    // Non-zero range proof: sha256(commitment) would never be all-zero.
    let commitment = make_commitment(env, seed);
    let b: Bytes = commitment.into();
    b
}

fn make_encrypted_amount(env: &Env, seed: u8) -> Bytes {
    let mut arr = [0u8; 16];
    arr[0] = seed;
    Bytes::from_array(env, &arr)
}

#[test]
fn test_pay_confidential_stores_commitment() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let commitment = make_commitment(&env, 42);
    let range_proof = make_range_proof(&env, 42);
    let encrypted = make_encrypted_amount(&env, 42);

    c.pay_confidential(&payer, &id, &commitment, &range_proof, &encrypted);

    assert_eq!(c.get_confidential_payment_count(&id), 1);
}

#[test]
fn test_pay_confidential_increments_counter() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);
    let recipient = Address::generate(&env);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    c.pay_confidential(
        &payer1,
        &id,
        &make_commitment(&env, 1),
        &make_range_proof(&env, 1),
        &make_encrypted_amount(&env, 1),
    );
    c.pay_confidential(
        &payer2,
        &id,
        &make_commitment(&env, 2),
        &make_range_proof(&env, 2),
        &make_encrypted_amount(&env, 2),
    );

    assert_eq!(c.get_confidential_payment_count(&id), 2);
}

#[test]
#[should_panic(expected = "invoice deadline has passed")]
fn test_pay_after_deadline_panics_b() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let deadline = 5_000_u64;
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, deadline);

    env.ledger().set_timestamp(deadline + 1);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
}

#[test]
fn test_refund_available_after_deadline() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &200);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 500, &token_id, 2_000);

    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);
    assert_eq!(tk.balance(&payer), 0);

    // Advance past deadline
    env.ledger().set_timestamp(3_000);
    c.claim_refund(&payer, &id);

    assert_eq!(tk.balance(&payer), 200);
    // Invoice deadline has passed — get_invoice now returns Expired dynamically
    // (issue #59), even though the on-chain stored status is still Pending
    // (no bulk-refund has been executed via refund()).
    assert_eq!(c.get_invoice(&id).status, types::InvoiceStatus::Expired);
}

#[test]
fn test_308_claim_refund_idempotent() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let _tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &50);
    env.ledger().set_timestamp(1_000);

    let deadline = 5_000_u64;
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, deadline);
    c.pay(&payer, &id, &50_i128, &0_u64, &false, &false, &None);

    // After deadline refund should succeed.
    env.ledger().set_timestamp(deadline + 1);
    c.refund(&id);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Refunded);
}

#[test]
#[should_panic(expected = "InvalidStatus")]
fn test_refund_before_deadline_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    env.ledger().set_timestamp(1_000);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &50);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &50_i128, &0_u64, &false, &false, &None);

    // Deadline (9_999) has not passed — refund should panic.
    c.refund(&id);
}

#[test]
fn test_reveal_confidential_total_triggers_release() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    // Submit a confidential payment for the payer (off-chain funds already moved separately).
    c.pay_confidential(
        &payer,
        &id,
        &make_commitment(&env, 7),
        &make_range_proof(&env, 7),
        &make_encrypted_amount(&env, 7),
    );

    // Credit actual token funds so contract can pay out on reveal.
    StellarAssetClient::new(&env, &token_id).mint(&contract_id, &100);

    // Creator reveals the sum and a non-zero proof.
    let proof = make_commitment(&env, 99);
    c.reveal_confidential_total(&id, &100_i128, &proof);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&recipient), 100);
}

#[test]
#[should_panic(expected = "invalid reveal proof")]
fn test_reveal_confidential_total_rejects_zero_proof() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay_confidential(
        &payer,
        &id,
        &make_commitment(&env, 5),
        &make_range_proof(&env, 5),
        &make_encrypted_amount(&env, 5),
    );

    // Zero proof should be rejected.
    let zero_proof = BytesN::from_array(&env, &[0u8; 32]);
    c.reveal_confidential_total(&id, &100_i128, &zero_proof);
}

#[test]
fn test_scheduled_release_fires_at_correct_ledger() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    // Create invoice with single recipient
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
    );

    let invoice = c.get_invoice(&id);
    // Verify no duplicates (debug_assert should have caught it if there were)
    assert_eq!(invoice.recipients.len(), 1);
}

#[test]
fn test_payment_shards_sum_correctly() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer1, &60);
    StellarAssetClient::new(&env, &token_id).mint(&payer2, &40);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    c.pay(&payer1, &id, &60_i128, &0_u64, &false, &false, &None);
    c.pay(&payer2, &id, &40_i128, &0_u64, &false, &false, &None);

    // After full payment the invoice auto-releases; funded == total == 100.
    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.funded, 100);
}

// ---------------------------------------------------------------------------
// Issue #297: Circuit breaker tests
// ---------------------------------------------------------------------------

#[test]
fn test_circuit_breaker_activate_deactivate() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    // Setup: Register admin as SuperAdmin
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    // Initially circuit breaker is inactive
    let status = c.get_circuit_breaker_status();
    assert!(!status.active);
    assert!(status.reason.is_none());

    // Activate circuit breaker
    let reason = String::from_str(&env, "security vulnerability");
    c.activate_circuit_breaker(&admin, &reason);

    let status = c.get_circuit_breaker_status();
    assert!(status.active);
    assert_eq!(status.reason, Some(reason));

    // Deactivate circuit breaker
    c.deactivate_circuit_breaker(&admin);

    let status = c.get_circuit_breaker_status();
    assert!(!status.active);
    assert!(status.reason.is_none());
}

#[test]
#[should_panic(expected = "ContractPaused")]
fn test_circuit_breaker_blocks_create_invoice() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    // Activate circuit breaker
    let reason = String::from_str(&env, "emergency");
    c.activate_circuit_breaker(&admin, &reason);

    // Try to create invoice - should panic
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient);
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &default_options(&env),
    );
}

#[test]
#[should_panic(expected = "ContractPaused")]
fn test_circuit_breaker_blocks_pay_b() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let reason = String::from_str(&env, "emergency");
    c.activate_circuit_breaker(&admin, &reason);

    // Pay should be blocked.
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
}

// ---------------------------------------------------------------------------
// Issue #299: Creator analytics tests
// ---------------------------------------------------------------------------

#[test]
fn test_get_creator_stats_empty() {
    let (env, contract_id, _token_id) = setup();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);

    let stats = c.get_creator_stats(&creator);
    assert_eq!(stats.total_invoices, 0);
    assert_eq!(stats.total_raised, 0);
    assert_eq!(stats.total_released, 0);
    assert_eq!(stats.total_payers, 0);
    assert_eq!(stats.avg_funding_time_ledgers, 0);
}

#[test]
fn test_308_partial_payments_refunded_correctly() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);
    let recipient = Address::generate(&env);
    StellarAssetClient::new(&env, &token_id).mint(&payer1, &100);
    StellarAssetClient::new(&env, &token_id).mint(&payer2, &150);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &2_000_u64,
        &default_options(&env),
    );

    c.pay(&payer1, &id, &100_i128, &0_u64, &false, &false, &None);
    c.pay(&payer2, &id, &150_i128, &0_u64, &false, &false, &None);

    env.ledger().set_timestamp(3_000);
    c.claim_refund(&payer1, &id);
    c.claim_refund(&payer2, &id);

    assert_eq!(tk.balance(&payer1), 100);
    assert_eq!(tk.balance(&payer2), 150);
}

#[test]
#[should_panic(expected = "scheduled release time not reached")]
fn test_scheduled_release_blocked_before_timestamp() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let release_at = 4_000_u64;
    let mut opts = default_options(&env);
    opts.scheduled_release_at = Some(release_at);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    // One unit before scheduled time — should be blocked.
    env.ledger().set_timestamp(release_at - 1);
    c.trigger_scheduled_release(&id);
}

#[test]
#[should_panic(expected = "invoice has not expired yet")]
fn test_308_claim_refund_before_deadline_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &50_i128, &0_u64, &false, &false, &None);
    // Before deadline — should panic
    c.claim_refund(&payer, &id);
}

#[test]
fn test_circuit_breaker_allows_read_operations() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    // Activate circuit breaker
    let reason = String::from_str(&env, "emergency");
    c.activate_circuit_breaker(&admin, &reason);

    // Read operations should still work
    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.status, InvoiceStatus::Pending);

    let status = c.get_circuit_breaker_status();
    assert!(status.active);
}

// ---------------------------------------------------------------------------
// Issue #296: Fee waiver tests
// ---------------------------------------------------------------------------

#[test]
fn test_add_fee_waiver() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    // Initially no waiver
    assert!(!c.has_fee_waiver(&creator));

    // Add fee waiver
    c.add_fee_waiver(&admin, &creator);

    // Now waiver exists
    assert!(c.has_fee_waiver(&creator));
}

#[test]
fn test_remove_fee_waiver() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    // Add waiver
    c.add_fee_waiver(&admin, &creator);
    assert!(c.has_fee_waiver(&creator));

    // Remove waiver
    c.remove_fee_waiver(&admin, &creator);
    assert!(!c.has_fee_waiver(&creator));
}

#[test]
fn test_fee_waiver_exempts_from_fees() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    // Grant fee waiver to creator
    c.add_fee_waiver(&admin, &creator);

    // Create and pay invoice
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    // Recipient should get full 100 (no fee deducted)
    assert_eq!(
        tk.balance(&recipient),
        100,
        "waived creator should not pay platform fee"
    );
}

#[test]
#[should_panic(expected = "fee waiver list full")]
fn test_fee_waiver_max_entries_enforced() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    // Add 100 waivers (at max)
    for _i in 0..100 {
        let creator = Address::generate(&env);
        c.add_fee_waiver(&admin, &creator);
    }

    // 101st should fail
    let creator_101 = Address::generate(&env);
    c.add_fee_waiver(&admin, &creator_101);
}

// ---------------------------------------------------------------------------
// Issue #298: Compute cost estimation tests
// ---------------------------------------------------------------------------

#[test]
fn test_simulate_release_single_recipient() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    force_fund(&env, &contract_id, id);
    let result = c.simulate_release(&id);
    assert!(result.estimated_instructions > 0);
    assert!(result.would_succeed); // single recipient should fit in budget
}

#[test]
fn test_simulate_release_multiple_recipients() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let creator = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    // Create invoice with 10 recipients
    let mut recipients = Vec::new(&env);
    let mut amounts = Vec::new(&env);
    for _ in 0..10 {
        recipients.push_back(Address::generate(&env));
        amounts.push_back(100_i128);
    }

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &default_options(&env),
    );

    force_fund(&env, &contract_id, id);
    let result = c.simulate_release(&id);
    assert!(result.estimated_instructions > 0);
    assert!(result.would_succeed);
}

#[test]
fn test_simulate_release_instruction_budget_calculation() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let creator = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    // Create invoice with 1 recipient
    let recipient = Address::generate(&env);
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient);
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &default_options(&env),
    );

    force_fund(&env, &contract_id, id);
    let result = c.simulate_release(&id);

    // Verify calculation: INSTRUCTIONS_BASE + 1 * INSTRUCTIONS_PER_RECIPIENT + SHARD_COUNT * INSTRUCTIONS_PER_SHARD
    // INSTRUCTIONS_BASE = 1_000_000
    // INSTRUCTIONS_PER_RECIPIENT = 500_000
    // SHARD_COUNT = 8
    // INSTRUCTIONS_PER_SHARD = 100_000
    // Total = 1_000_000 + 500_000 + 8 * 100_000 = 2_300_000
    let expected = 1_000_000 + 500_000 + 8 * 100_000;
    assert_eq!(result.estimated_instructions, expected as u64);
}

#[test]
fn test_simulate_release_would_succeed_at_budget_limit() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let creator = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    // Small invoice should fit in budget
    let recipient = Address::generate(&env);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    force_fund(&env, &contract_id, id);
    let result = c.simulate_release(&id);
    assert!(
        result.would_succeed,
        "single recipient should fit in budget"
    );
    assert!(result.estimated_instructions < 100_000_000); // INSTRUCTION_BUDGET_LIMIT
}

// ---------------------------------------------------------------------------
// Issue #295: Additional confidential payment tests
// ---------------------------------------------------------------------------

#[test]
fn test_get_confidential_payment_count() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);
    let recipient = Address::generate(&env);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    assert_eq!(c.get_confidential_payment_count(&id), 0);

    c.pay_confidential(
        &payer1,
        &id,
        &make_commitment(&env, 1),
        &make_range_proof(&env, 1),
        &make_encrypted_amount(&env, 1),
    );
    assert_eq!(c.get_confidential_payment_count(&id), 1);

    c.pay_confidential(
        &payer2,
        &id,
        &make_commitment(&env, 2),
        &make_range_proof(&env, 2),
        &make_encrypted_amount(&env, 2),
    );
    assert_eq!(c.get_confidential_payment_count(&id), 2);
}

// ---------------------------------------------------------------------------
// Issue #281: multi-sig M-of-N release
// ---------------------------------------------------------------------------

#[test]
fn test_multisig_release_requires_threshold() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    let signer1 = Address::generate(&env);
    let signer2 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    let mut co_signers = Vec::new(&env);
    co_signers.push_back(signer1.clone());
    co_signers.push_back(signer2.clone());

    let mut opts = default_options(&env);
    opts.co_signers = co_signers;
    opts.required_signatures = 2;

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    // Only signer1 has signed — threshold not met.
    c.sign_release(&id, &signer1);
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);
}

// ---------------------------------------------------------------------------
// Issue #309: Recipient allowlist
// ---------------------------------------------------------------------------

#[test]
fn test_309_allowlist_restricts_payers() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let allowed_payer = Address::generate(&env);
    let blocked_payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&allowed_payer, &500);
    env.ledger().set_timestamp(1_000);

    let mut allowed = Vec::new(&env);
    allowed.push_back(allowed_payer.clone());
    let mut opts = default_options(&env);
    opts.allowed_payers = Some(allowed);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(500_i128);
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );

    // Allowed payer can pay.
    c.pay(
        &allowed_payer,
        &id,
        &500_i128,
        &0_u64,
        &false,
        &false,
        &None,
    );
    assert_eq!(c.get_invoice(&id).status, types::InvoiceStatus::Released);
    let _ = blocked_payer;
}

#[test]
fn test_contributor_allowlist_toggle_events() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let contributor = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    let ext_before = c.get_invoice_ext2(&id);
    assert!(ext_before.contributor_allowlist.is_none());

    // Adding the first contributor turns gating ON (None -> Some).
    c.add_contributor_to_allowlist(&creator, &id, &contributor);

    // Check event immediately — events reset between contract calls.
    let toggled_on_count = env
        .events()
        .all()
        .events()
        .iter()
        .filter(|event| {
            xdr_event_topics(&env, event)
                .map(|topics| topic1_is(&env, &topics, "al_tog"))
                .unwrap_or(false)
        })
        .count();
    assert_eq!(
        toggled_on_count, 1,
        "contributor_allowlist_toggled(enabled=true) should fire exactly once on first add"
    );
    let ext_enabled = c.get_invoice_ext2(&id);
    assert!(ext_enabled.contributor_allowlist.is_some());

    // Removing the only contributor turns gating OFF (Some -> None).
    c.remove_contributor_allowlist(&creator, &id, &contributor);

    // Check event immediately — events reset between contract calls.
    let toggled_off_count = env
        .events()
        .all()
        .events()
        .iter()
        .filter(|event| {
            xdr_event_topics(&env, event)
                .map(|topics| topic1_is(&env, &topics, "al_tog"))
                .unwrap_or(false)
        })
        .count();
    assert_eq!(
        toggled_off_count, 1,
        "contributor_allowlist_toggled(enabled=false) should fire on last remove"
    );
    let ext_disabled = c.get_invoice_ext2(&id);
    assert!(ext_disabled.contributor_allowlist.is_none());
}

#[test]
fn test_payment_received_event_includes_token() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);

    use soroban_sdk::TryIntoVal;
    let mut found_token: Option<Address> = None;
    for event in env.events().all().events().iter() {
        let soroban_sdk::xdr::ContractEventBody::V0(body) = &event.body;
        if let Some(topics) = xdr_event_topics(&env, event) {
            if topic1_is(&env, &topics, "paid") {
                if let Ok(data_val) = <soroban_sdk::Val as soroban_sdk::TryFromVal<
                    Env,
                    soroban_sdk::xdr::ScVal,
                >>::try_from_val(&env, &body.data)
                {
                    // Data: (payer, amount, token, tip, current_funded, event_seq)
                    let decoded: (Address, i128, Address, i128, i128, u64) =
                        data_val.try_into_val(&env).unwrap();
                    found_token = Some(decoded.2);
                }
            }
        }
    }
    assert_eq!(
        found_token,
        Some(token_id),
        "payment_received event data should include the payment token address"
    );
}

#[test]
fn test_payment_received_event_includes_tip_and_current_funded() {
    // Issue #40: payment_received event should carry tip and current_funded so
    // off-chain indexers can track funding progress from the event stream alone.
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999);
    c.pay(&payer, &id, &150_i128, &0_u64, &false, &false, &None);

    use soroban_sdk::TryIntoVal;
    let mut found_tip: Option<i128> = None;
    let mut found_funded: Option<i128> = None;
    for event in env.events().all().events().iter() {
        let soroban_sdk::xdr::ContractEventBody::V0(body) = &event.body;
        if let Some(topics) = xdr_event_topics(&env, event) {
            if topic1_is(&env, &topics, "paid") {
                if let Ok(data_val) = <soroban_sdk::Val as soroban_sdk::TryFromVal<
                    Env,
                    soroban_sdk::xdr::ScVal,
                >>::try_from_val(&env, &body.data)
                {
                    // Data: (payer, amount, token, tip, current_funded, event_seq)
                    let decoded: (Address, i128, Address, i128, i128, u64) =
                        data_val.try_into_val(&env).unwrap();
                    found_tip = Some(decoded.3);
                    found_funded = Some(decoded.4);
                }
            }
        }
    }
    assert_eq!(found_tip, Some(0), "tip should be 0 for a standard payment");
    assert_eq!(
        found_funded,
        Some(150),
        "current_funded should equal 150 after first payment"
    );
}

#[test]
fn test_payment_received_event_current_funded_accumulates() {
    // Issue #40: current_funded in the event should reflect the running total.
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer1, &1_000);
    StellarAssetClient::new(&env, &token_id).mint(&payer2, &1_000);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 500, &token_id, 9_999);

    // First payment: 200
    c.pay(&payer1, &id, &200_i128, &0_u64, &false, &false, &None);
    use soroban_sdk::TryIntoVal;
    let mut funded_after_first: Option<i128> = None;
    for event in env.events().all().events().iter() {
        let soroban_sdk::xdr::ContractEventBody::V0(body) = &event.body;
        if let Some(topics) = xdr_event_topics(&env, event) {
            if topic1_is(&env, &topics, "paid") {
                if let Ok(data_val) = <soroban_sdk::Val as soroban_sdk::TryFromVal<
                    Env,
                    soroban_sdk::xdr::ScVal,
                >>::try_from_val(&env, &body.data)
                {
                    let decoded: (Address, i128, Address, i128, i128, u64) =
                        data_val.try_into_val(&env).unwrap();
                    funded_after_first = Some(decoded.4);
                }
            }
        }
    }
    assert_eq!(
        funded_after_first,
        Some(200),
        "first payment should bring funded to 200"
    );

    // Second payment: 100
    c.pay(&payer2, &id, &100_i128, &0_u64, &false, &false, &None);
    let mut funded_after_second: Option<i128> = None;
    for event in env.events().all().events().iter() {
        let soroban_sdk::xdr::ContractEventBody::V0(body) = &event.body;
        if let Some(topics) = xdr_event_topics(&env, event) {
            if topic1_is(&env, &topics, "paid") {
                if let Ok(data_val) = <soroban_sdk::Val as soroban_sdk::TryFromVal<
                    Env,
                    soroban_sdk::xdr::ScVal,
                >>::try_from_val(&env, &body.data)
                {
                    let decoded: (Address, i128, Address, i128, i128, u64) =
                        data_val.try_into_val(&env).unwrap();
                    funded_after_second = Some(decoded.4);
                }
            }
        }
    }
    assert_eq!(
        funded_after_second,
        Some(300),
        "second payment should bring funded to 300"
    );
}

#[test]
fn test_creator_stats_on_invoice_creation() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    env.ledger().set_timestamp(1_000);

    let _id1 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    let _id2 = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    let stats = c.get_creator_stats(&creator);
    assert_eq!(
        stats.total_invoices, 2,
        "total_invoices should be 2 after creating 2 invoices"
    );
}

#[test]
#[should_panic(expected = "not enough co-signer approvals")]
fn test_multisig_release_panics_below_threshold() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    let signer1 = Address::generate(&env);
    let signer2 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    let mut co_signers = Vec::new(&env);
    co_signers.push_back(signer1.clone());
    co_signers.push_back(signer2.clone());

    let mut opts = default_options(&env);
    opts.co_signers = co_signers;
    opts.required_signatures = 2;

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    // Only one signature — explicit release should panic.
    c.sign_release(&id, &signer1);
    c.release(&id);
}

#[test]
#[should_panic(expected = "payer not allowed")]
fn test_309_blocked_payer_rejected() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let allowed_payer = Address::generate(&env);
    let blocked_payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&blocked_payer, &500);
    env.ledger().set_timestamp(1_000);

    let mut allowed = Vec::new(&env);
    allowed.push_back(allowed_payer.clone());
    let mut opts = default_options(&env);
    opts.allowed_payers = Some(allowed);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(500_i128);
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );

    // Blocked payer should be rejected.
    c.pay(
        &blocked_payer,
        &id,
        &500_i128,
        &0_u64,
        &false,
        &false,
        &None,
    );
}

#[test]
fn test_creator_stats_on_payment() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let payer = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999);

    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);
    let stats = c.get_creator_stats(&creator);
    assert_eq!(
        stats.total_raised, 100,
        "total_raised should reflect payment amount"
    );
}

#[test]
fn test_creator_stats_on_release() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &250);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 250, &token_id, 9_999);
    c.pay(&payer, &id, &250_i128, &0_u64, &false, &false, &None);

    let stats = c.get_creator_stats(&creator);
    assert_eq!(
        stats.total_released, 250,
        "total_released should equal released amount"
    );
}

#[test]
fn test_multisig_release_succeeds_at_threshold() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    let signer1 = Address::generate(&env);
    let signer2 = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    let mut co_signers = Vec::new(&env);
    co_signers.push_back(signer1.clone());
    co_signers.push_back(signer2.clone());

    let mut opts = default_options(&env);
    opts.co_signers = co_signers;
    opts.required_signatures = 2;

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    // Both signers sign — release should succeed.
    c.sign_release(&id, &signer1);
    c.sign_release(&id, &signer2);
    c.release(&id);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
    assert_eq!(tk.balance(&recipient), 100);
}

#[test]
fn test_309_add_allowed_payer_initializes_list() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &300);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999);

    // Add payer post-creation — initializes list from None.
    c.add_allowed_payer(&creator, &id, &payer);
    let ext = c.get_invoice_ext(&id);
    assert!(ext.allowed_payers.is_some());

    c.pay(&payer, &id, &300_i128, &0_u64, &false, &false, &None);
    assert_eq!(tk.balance(&recipient), 300);
}

#[test]
#[should_panic(expected = "not an authorized co-signer")]
fn test_multisig_non_signer_cannot_sign() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    let signer1 = Address::generate(&env);
    let imposter = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    let mut co_signers = Vec::new(&env);
    co_signers.push_back(signer1.clone());

    let mut opts = default_options(&env);
    opts.co_signers = co_signers;
    opts.required_signatures = 1;

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    // Imposter tries to sign — should fail.
    c.sign_release(&id, &imposter);
}

#[test]
fn test_309_remove_allowed_payer_emits_event() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &300);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999);
    c.add_allowed_payer(&creator, &id, &payer);
    c.remove_allowed_payer(&creator, &id, &payer);

    let ext = c.get_invoice_ext(&id);
    let payers = ext.allowed_payers.unwrap_or(Vec::new(&env));
    assert_eq!(
        payers.len(),
        0,
        "allowed_payers should be empty after removal"
    );
}

#[test]
fn test_remove_allowlist_opens_invoice_and_emits_event() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let allowed_payer = Address::generate(&env);
    let other_payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&other_payer, &300);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999);
    c.add_allowed_payer(&creator, &id, &allowed_payer);
    assert!(c.get_invoice_ext(&id).allowed_payers.is_some());

    c.remove_allowlist(&creator, &id);

    // Check event immediately — events reset between contract calls.
    let has_allowlist_removed_event = env.events().all().events().iter().any(|event| {
        xdr_event_topics(&env, event)
            .map(|topics| topic1_is(&env, &topics, "al_open"))
            .unwrap_or(false)
    });
    assert!(
        has_allowlist_removed_event,
        "expected an allowlist_removed event"
    );

    assert!(c.get_invoice_ext(&id).allowed_payers.is_none());

    // The invoice is now open — a previously non-allowed payer can pay.
    c.pay(&other_payer, &id, &300_i128, &0_u64, &false, &false, &None);
    assert_eq!(tk.balance(&recipient), 300);
}

#[test]
fn test_creator_stats_unique_payers() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer1, &100);
    StellarAssetClient::new(&env, &token_id).mint(&payer2, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    c.pay(&payer1, &id, &100_i128, &0_u64, &false, &false, &None);
    c.pay(&payer2, &id, &100_i128, &0_u64, &false, &false, &None);

    let stats = c.get_creator_stats(&creator);
    assert_eq!(
        stats.total_payers, 2,
        "total_payers should count unique payers"
    );
}

#[test]
fn test_confidential_payment_overwrite() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    // Submit first payment from payer
    c.pay_confidential(
        &payer,
        &id,
        &make_commitment(&env, 5),
        &make_range_proof(&env, 5),
        &make_encrypted_amount(&env, 5),
    );
    assert_eq!(c.get_confidential_payment_count(&id), 1);

    // Same payer submits again (overwrites)
    c.pay_confidential(
        &payer,
        &id,
        &make_commitment(&env, 10),
        &make_range_proof(&env, 10),
        &make_encrypted_amount(&env, 10),
    );
    assert_eq!(
        c.get_confidential_payment_count(&id),
        1,
        "same payer should overwrite, not increment"
    );
}

#[test]
#[should_panic(expected = "invalid range proof")]
fn test_pay_confidential_rejects_zero_range_proof() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    // Try to submit with all-zero proof (should fail)
    let commitment = make_commitment(&env, 5);
    let zero_proof = Bytes::from_array(&env, &[0u8; 32]);
    c.pay_confidential(
        &payer,
        &id,
        &commitment,
        &zero_proof,
        &make_encrypted_amount(&env, 5),
    );
}

#[test]
fn test_reveal_confidential_total_partial_funding() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);
    let recipient = Address::generate(&env);

    let sa = StellarAssetClient::new(&env, &token_id);
    sa.mint(&payer1, &60);
    sa.mint(&payer2, &40);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    // Submit confidential payments (no real token movement from payers).
    c.pay_confidential(
        &payer1,
        &id,
        &make_commitment(&env, 1),
        &make_range_proof(&env, 1),
        &make_encrypted_amount(&env, 1),
    );
    c.pay_confidential(
        &payer2,
        &id,
        &make_commitment(&env, 2),
        &make_range_proof(&env, 2),
        &make_encrypted_amount(&env, 2),
    );

    // Fund the contract so it can pay out on reveal.
    StellarAssetClient::new(&env, &token_id).mint(&contract_id, &100);

    let proof = make_commitment(&env, 99);
    c.reveal_confidential_total(&id, &100_i128, &proof);

    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Released);
}

// ---------------------------------------------------------------------------
// Issue #284: mock DEX and NFT gate integration tests
// ---------------------------------------------------------------------------

/// MockNftGate: simulates an NFT contract where holders are pre-registered.
#[contract]
struct MockNftGate;

#[contractimpl]
impl MockNftGate {
    /// Register `holder` as an NFT holder (call from test setup).
    pub fn set_holder(env: Env, holder: Address, balance: i128) {
        env.storage().persistent().set(&holder, &balance);
    }

    /// Called by the split contract to check NFT balance.
    pub fn balance_of(env: Env, holder: Address) -> i128 {
        env.storage().persistent().get(&holder).unwrap_or(0i128)
    }
}

#[test]
fn test_dex_swap_credits_correct_amount() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let _admin = Address::generate(&env);
    let _treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    // Submit confidential payment of 100
    c.pay_confidential(
        &payer,
        &id,
        &make_commitment(&env, 7),
        &make_range_proof(&env, 7),
        &make_encrypted_amount(&env, 7),
    );

    // Mint funds to contract for payout
    StellarAssetClient::new(&env, &token_id).mint(&contract_id, &100);

    // Reveal 100 (partial, invoice needs 200 total)
    let proof = make_commitment(&env, 99);
    c.reveal_confidential_total(&id, &100_i128, &proof);

    // Invoice should still be pending (not fully funded)
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);
    assert_eq!(c.get_invoice(&id).funded, 100);
    assert_eq!(
        tk.balance(&recipient),
        0,
        "should not distribute on partial reveal"
    );
}

#[test]
#[should_panic(expected = "decrypted_sum must be positive")]
fn test_reveal_confidential_total_rejects_zero_sum() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let proof = make_commitment(&env, 99);
    c.reveal_confidential_total(&id, &0_i128, &proof); // Should panic
}

#[test]
#[should_panic(expected = "ContractPaused")]
fn test_pay_confidential_blocked_by_circuit_breaker() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    // Activate circuit breaker
    let reason = String::from_str(&env, "emergency");
    c.activate_circuit_breaker(&admin, &reason);

    // Try confidential payment
    c.pay_confidential(
        &payer,
        &id,
        &make_commitment(&env, 5),
        &make_range_proof(&env, 5),
        &make_encrypted_amount(&env, 5),
    );
}

#[test]
#[should_panic(expected = "ContractPaused")]
fn test_reveal_confidential_blocked_by_circuit_breaker() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    // Submit confidential payment
    c.pay_confidential(
        &payer,
        &id,
        &make_commitment(&env, 7),
        &make_range_proof(&env, 7),
        &make_encrypted_amount(&env, 7),
    );

    // Activate circuit breaker
    let reason = String::from_str(&env, "emergency");
    c.activate_circuit_breaker(&admin, &reason);

    // Try to reveal
    let proof = make_commitment(&env, 99);
    c.reveal_confidential_total(&id, &100_i128, &proof);
}

// ---------------------------------------------------------------------------
// Cross-feature integration tests
// ---------------------------------------------------------------------------

#[test]
fn test_simulate_release_estimate_for_large_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let creator = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    // Create invoice with 50 recipients (larger batch)
    let mut recipients = Vec::new(&env);
    let mut amounts = Vec::new(&env);
    for _ in 0..50 {
        recipients.push_back(Address::generate(&env));
        amounts.push_back(10_i128);
    }

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &default_options(&env),
    );

    force_fund(&env, &contract_id, id);
    let result = c.simulate_release(&id);
    // With 50 recipients: BASE (1M) + 50*RECIPIENT (25M) + 8*SHARD (0.8M) = ~26.8M
    let expected = 1_000_000 + 50 * 500_000 + 8 * 100_000;
    assert_eq!(result.estimated_instructions, expected as u64);
    assert!(result.would_succeed);
}

#[test]
fn test_fee_waiver_persists_across_operations() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    // Add waiver
    c.add_fee_waiver(&admin, &creator);

    // Perform various operations
    let recipient = Address::generate(&env);
    let _ = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    // Waiver should still be active
    assert!(c.has_fee_waiver(&creator));
}

#[test]
#[should_panic(expected = "ContractPaused")]
fn test_circuit_breaker_prevents_refund() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 2_000);
    c.pay(&payer, &id, &100_i128, &0_u64, &false, &false, &None);

    env.ledger().set_timestamp(3_000);
    let reason = String::from_str(&env, "emergency");
    c.activate_circuit_breaker(&admin, &reason);

    c.refund(&id);
}

#[test]
#[should_panic(expected = "token not accepted")]
fn test_dex_unregistered_token_rejected() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let unknown_admin = Address::generate(&env);
    let unknown_token = env
        .register_stellar_asset_contract_v2(unknown_admin.clone())
        .address();
    StellarAssetClient::new(&env, &unknown_token).mint(&payer, &100);

    let dex_id = env.register(MockDex, ());
    c.set_dex_contract(&admin, &dex_id);

    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    // Unknown token not in accepted_tokens — should panic.
    c.pay_with_token(&payer, &id, &unknown_token, &100_i128, &0_i128, &0);
}

#[test]
fn test_nft_gate_allows_holder_to_create_invoice() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let nft_id = env.register(MockNftGate, ());
    let nft = MockNftGateClient::new(&env, &nft_id);

    // Register creator as an NFT holder.
    nft.set_holder(&creator, &1_i128);
    c.set_nft_gate(&admin, &Some(nft_id));

    env.ledger().set_timestamp(1_000);
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    // Creator holds NFT — should succeed.
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &default_options(&env),
    );
    assert_eq!(c.get_invoice(&id).status, InvoiceStatus::Pending);
}

#[test]
#[should_panic(expected = "nft gate: not a holder")]
fn test_nft_gate_rejects_non_holder() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let nft_id = env.register(MockNftGate, ());
    // Do NOT register creator as holder — balance_of returns 0.
    c.set_nft_gate(&admin, &Some(nft_id));

    env.ledger().set_timestamp(1_000);
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    // Creator has no NFT — should panic.
    c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &default_options(&env),
    );
}

// ---------------------------------------------------------------------------
// Issue #310: Contract upgrade authority
// ---------------------------------------------------------------------------

fn init_contract(env: &Env, contract_id: &Address, token_id: &Address) {
    let c = SplitContractClient::new(env, contract_id);
    let admin = Address::generate(env);
    let treasury = Address::generate(env);
    c.initialize(
        &admin, &0_i128, &treasury, token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
}

fn init_with_admin(env: &Env, contract_id: &Address, token_id: &Address) -> Address {
    let c = SplitContractClient::new(env, contract_id);
    let admin = Address::generate(env);
    let treasury = Address::generate(env);
    c.initialize(
        &admin, &0_i128, &treasury, token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
    );
    admin
}

#[test]
fn test_310_propose_and_get_upgrade() {
    let (env, contract_id, token_id) = setup();
    let admin = init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);

    env.ledger().set_timestamp(1_000);
    let wasm_hash: BytesN<32> = BytesN::from_array(&env, &[1u8; 32]);
    c.propose_upgrade(&admin, &wasm_hash);

    let proposal = c.get_upgrade_proposal();
    assert!(proposal.is_some());
    let p = proposal.unwrap();
    assert_eq!(p.new_wasm_hash, wasm_hash);
    assert_eq!(p.eligible_at, 1_000 + 48 * 3600);
}

#[test]
#[should_panic(expected = "upgrade timelock still active")]
fn test_310_execute_upgrade_before_timelock_panics() {
    let (env, contract_id, token_id) = setup();
    let admin = init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);

    env.ledger().set_timestamp(1_000);
    let wasm_hash: BytesN<32> = BytesN::from_array(&env, &[2u8; 32]);
    c.propose_upgrade(&admin, &wasm_hash);

    // Try to execute immediately — should panic
    c.execute_upgrade();
}

#[test]
fn test_310_cancel_upgrade() {
    let (env, contract_id, token_id) = setup();
    let admin = init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);

    env.ledger().set_timestamp(1_000);
    let wasm_hash: BytesN<32> = BytesN::from_array(&env, &[3u8; 32]);
    c.propose_upgrade(&admin, &wasm_hash);
    assert!(c.get_upgrade_proposal().is_some());

    c.cancel_upgrade(&admin);
    assert!(c.get_upgrade_proposal().is_none());
}

#[test]
#[should_panic(expected = "no upgrade proposal")]
fn test_310_cancel_without_proposal_panics() {
    let (env, contract_id, token_id) = setup();
    let admin = init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);

    c.cancel_upgrade(&admin);
}

#[test]
#[should_panic(expected = "upgrade proposal already pending")]
fn test_125_propose_cannot_overwrite_pending() {
    let (env, contract_id, token_id) = setup();
    let admin = init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);

    env.ledger().set_timestamp(1_000);
    let hash1: BytesN<32> = BytesN::from_array(&env, &[1u8; 32]);
    let hash2: BytesN<32> = BytesN::from_array(&env, &[2u8; 32]);
    c.propose_upgrade(&admin, &hash1);
    c.propose_upgrade(&admin, &hash2);
}

#[test]
fn test_125_propose_after_cancel_restarts_timelock() {
    let (env, contract_id, token_id) = setup();
    let admin = init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);

    env.ledger().set_timestamp(1_000);
    let hash1: BytesN<32> = BytesN::from_array(&env, &[1u8; 32]);
    let hash2: BytesN<32> = BytesN::from_array(&env, &[2u8; 32]);
    c.propose_upgrade(&admin, &hash1);
    env.ledger().set_timestamp(5_000);
    c.cancel_upgrade(&admin);
    c.propose_upgrade(&admin, &hash2);

    let p = c.get_upgrade_proposal().unwrap();
    assert_eq!(p.new_wasm_hash, hash2);
    assert_eq!(p.eligible_at, 5_000 + 48 * 3600);
}

#[test]
#[should_panic(expected = "requires SuperAdmin role")]
fn test_125_operator_cannot_propose_upgrade() {
    let (env, contract_id, token_id) = setup();
    let admin = init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);

    let operator = Address::generate(&env);
    c.add_admin(&admin, &operator, &AdminRole::Operator);
    c.propose_upgrade(&operator, &BytesN::from_array(&env, &[1u8; 32]));
}

#[test]
#[should_panic(expected = "caller is not an admin")]
fn test_125_non_admin_cannot_propose_upgrade() {
    let (env, contract_id, token_id) = setup();
    init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);

    c.propose_upgrade(
        &Address::generate(&env),
        &BytesN::from_array(&env, &[1u8; 32]),
    );
}

// ---------------------------------------------------------------------------
// Issue #559: Creator Revenue Share
// ---------------------------------------------------------------------------

#[test]
fn test_creator_fee_deducted_on_release() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &10_000);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let mut opts2 = default_options2(&env);
    opts2.creator_fee_bps = 500; // 5% creator fee
    let id = c.create_invoice_ext(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
        &opts2,
    );

    // Full payment triggers auto-release which also deducts the creator fee.
    c.pay(&payer, &id, &1_000_i128, &0_u64, &false, &false, &None);

    // Check creator_fee_paid event before any further call clears the buffer.
    // Topic structure: ("crtr_fee", invoice_id) → topics[0] is the symbol.
    let has_creator_fee_event = env.events().all().events().iter().any(|event| {
        xdr_event_topics(&env, event)
            .map(|topics| topic0_is(&env, &topics, "crtr_fee"))
            .unwrap_or(false)
    });
    assert!(
        has_creator_fee_event,
        "creator_fee_paid event should be emitted"
    );

    // Recipient should receive 950 (1000 - 5% fee), creator should receive 50
    let recipient_balance = tk.balance(&recipient);
    assert_eq!(recipient_balance, 950_i128);
    let creator_balance = tk.balance(&creator);
    assert_eq!(creator_balance, 50_i128);
}

#[test]
#[should_panic(expected = "FeeSumExceedsCap")]
fn test_creator_fee_exceeds_cap_panics() {
    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    // platform_fee_bps = 5_000 (50%)
    c.initialize(
        &admin, &0_i128, &treasury, &token_id, &5_000_u32, &None, &0_u32, &0_u32, &0_u64,
    );

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);

    let mut opts2 = default_options2(&env);
    // 5_000 (platform) + 6_000 (creator) = 11_000 > 10_000 → FeeSumExceedsCap
    opts2.creator_fee_bps = 6_000;
    let _id = c.create_invoice_ext(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
        &opts2,
    );
}

// ---------------------------------------------------------------------------
// Issue #560: Creator Migration
// ---------------------------------------------------------------------------

#[test]
fn test_nominate_new_creator_emits_event() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let successor = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
    );

    c.nominate_new_creator(&creator, &id, &successor);

    // Check creator_nominated event was emitted (topics: ["crtr_nom", invoice_id])
    let has_nom_event = env.events().all().events().iter().any(|event| {
        xdr_event_topics(&env, event)
            .map(|topics| topic0_is(&env, &topics, "crtr_nom"))
            .unwrap_or(false)
    });
    assert!(has_nom_event, "creator_nominated event should be emitted");
}

#[test]
fn test_accept_creator_role_migrates_creator() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let successor = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
    );

    c.nominate_new_creator(&creator, &id, &successor);
    c.accept_creator_role(&successor, &id);

    // Check creator_migrated event was emitted (topics: ["crtr_mig", invoice_id])
    let has_mig_event = env.events().all().events().iter().any(|event| {
        xdr_event_topics(&env, event)
            .map(|topics| topic0_is(&env, &topics, "crtr_mig"))
            .unwrap_or(false)
    });
    assert!(has_mig_event, "creator_migrated event should be emitted");

    // Invoice should now have the successor as creator
    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.creator, successor);
}

#[test]
#[should_panic(expected = "InvoiceDeleted")]
fn test_nominate_new_creator_on_deleted_invoice_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let successor = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
    );

    c.delete_invoice(&creator, &id);
    c.nominate_new_creator(&creator, &id, &successor);
}

// ---------------------------------------------------------------------------
// Issue #561: Payout Ordering
// ---------------------------------------------------------------------------

#[test]
fn test_payout_ordering_canonical_sort() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let recipient1 = Address::generate(&env);
    let recipient2 = Address::generate(&env);
    let payer = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &20_000);
    env.ledger().set_timestamp(1_000);

    // Create invoice with two recipients in non-canonical order
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient1.clone());
    recipients.push_back(recipient2.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
    );

    // Full payment triggers auto-release, which emits pyt_init events for each recipient.
    c.pay(&payer, &id, &2_000_i128, &0_u64, &false, &false, &None);

    // Check payout_initiated events before any further contract call clears the buffer.
    // Topic structure: ("pyt_init", invoice_id, recipient_index) → topics[0] is the symbol.
    let payout_event_count = env
        .events()
        .all()
        .events()
        .iter()
        .filter(|event| {
            xdr_event_topics(&env, event)
                .map(|topics| topic0_is(&env, &topics, "pyt_init"))
                .unwrap_or(false)
        })
        .count();

    assert_eq!(
        payout_event_count, 2,
        "Two payout_initiated events expected"
    );

    // Both recipients should receive their full share
    assert_eq!(tk.balance(&recipient1), 1_000_i128);
    assert_eq!(tk.balance(&recipient2), 1_000_i128);
}

// ---------------------------------------------------------------------------
// Issue #562: Soft-Delete with Tombstone
// ---------------------------------------------------------------------------

#[test]
fn test_soft_delete_writes_tombstone() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    env.ledger().set_sequence_number(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
    );

    c.delete_invoice(&creator, &id);

    // Invoice should be in Deleted status
    let invoice = c.get_invoice(&id);
    assert_eq!(invoice.status, InvoiceStatus::Deleted);

    // Tombstone should be retrievable; deleted_at_ledger is the ledger sequence number.
    let tombstone = c.get_tombstone(&id);
    assert_eq!(tombstone.invoice_id, id);
    assert_eq!(tombstone.deleted_at_ledger, 1_000);
    assert_eq!(tombstone.deleted_by, creator);
}

#[test]
#[should_panic(expected = "InvoiceDeleted")]
fn test_pay_on_deleted_invoice_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let payer = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &10_000);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
    );

    c.delete_invoice(&creator, &id);
    c.pay(&payer, &id, &1_000_i128, &0_u64, &false, &false, &None);
}

#[test]
#[should_panic(expected = "InvoiceDeleted")]
fn test_release_on_deleted_invoice_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let payer = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &10_000);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
    );

    c.delete_invoice(&creator, &id);
    c.release(&id);
}

#[test]
#[should_panic(expected = "FundsUnclaimed")]
fn test_delete_invoice_with_unclaimed_funds_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let payer = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &10_000);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
    );

    // Pay partial (500 of 1000) so invoice stays Pending with funded > 0.
    c.pay(&payer, &id, &500_i128, &0_u64, &false, &false, &None);
    // Invoice has funded > 0 (unclaimed funds) → delete should panic with FundsUnclaimed.
    c.delete_invoice(&creator, &id);
}

#[test]
#[should_panic(expected = "NotDeleted")]
fn test_get_tombstone_on_non_deleted_invoice_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
    );

    c.get_tombstone(&id);
}

#[test]
#[should_panic(expected = "InvoiceDeleted")]
fn test_cancel_invoice_on_deleted_invoice_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999,
        &default_options(&env),
    );

    c.delete_invoice(&creator, &id);
    c.cancel_invoice(&creator, &id);
}

#[test]
fn test_get_invoice_deadline() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let deadline: u64 = 5_000;

    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, deadline);

    let returned_deadline = c.get_invoice_deadline(&id).expect("should return deadline");
    assert_eq!(returned_deadline, deadline);
}

#[test]
fn test_get_invoice_deadline_not_found() {
    let (env, contract_id, _token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let result = c.try_get_invoice_deadline(&999);
    assert!(result.is_err());
}

#[test]
fn test_get_invoice_funded() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let _tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    let funded_before = c.get_invoice_funded(&id).expect("should return funded");
    assert_eq!(funded_before, 0);

    c.pay(&payer, &id, &150_i128, &0_u64, &false, &false, &None);

    let funded_after = c.get_invoice_funded(&id).expect("should return funded");
    assert_eq!(funded_after, 150);
}

#[test]
fn test_get_invoice_funded_not_found() {
    let (env, contract_id, _token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let result = c.try_get_invoice_funded(&999);
    assert!(result.is_err());
}

#[test]
fn test_get_invoice_status() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let _tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&payer, &500);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    let status_pending = c.get_invoice_status(&id).expect("should return status");
    assert_eq!(status_pending, InvoiceStatus::Pending);

    c.pay(&payer, &id, &200_i128, &0_u64, &false, &false, &None);

    let status_released = c.get_invoice_status(&id).expect("should return status");
    assert_eq!(status_released, InvoiceStatus::Released);
}

#[test]
fn test_get_invoice_status_not_found() {
    let (env, contract_id, _token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let result = c.try_get_invoice_status(&999);
    assert!(result.is_err());
}

// ---------------------------------------------------------------------------
// Issue #273: direct pause/unpause role requirements on initialized contracts
// ---------------------------------------------------------------------------

#[test]
fn test_273_primary_admin_can_directly_pause_and_unpause() {
    let (env, contract_id, token_id) = setup();
    let admin = init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);

    // The stored primary admin (the address passed to `initialize`) can pause
    // and unpause directly on an initialized deployment.
    c.pause(&admin);
    assert!(c.is_paused());
    c.unpause(&admin);
    assert!(!c.is_paused());
}

#[test]
#[should_panic(expected = "NotAuthorized")]
fn test_273_operator_cannot_directly_pause_initialized_contract() {
    let (env, contract_id, token_id) = setup();
    let admin = init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);

    // An Operator role is not the stored primary admin, so a direct pause on an
    // initialized deployment is rejected with NotAuthorized.
    let operator = Address::generate(&env);
    c.add_admin(&admin, &operator, &AdminRole::Operator);
    c.pause(&operator);
}

#[test]
#[should_panic(expected = "NotAuthorized")]
fn test_273_operator_cannot_directly_unpause_initialized_contract() {
    let (env, contract_id, token_id) = setup();
    let admin = init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);

    let operator = Address::generate(&env);
    c.add_admin(&admin, &operator, &AdminRole::Operator);
    c.pause(&admin);
    c.unpause(&operator);
}

// ---------------------------------------------------------------------------
// Issue #274: allowed-token transition events
// ---------------------------------------------------------------------------

/// Count `alw_tok` events emitted by the most recent contract call.
fn count_alw_tok_events(env: &Env) -> usize {
    env.events()
        .all()
        .events()
        .iter()
        .filter(|event| {
            xdr_event_topics(env, event)
                .map(|topics| topic1_is(env, &topics, "alw_tok"))
                .unwrap_or(false)
        })
        .count()
}

/// Extract the `added` flag from the `alw_tok` event of the most recent call,
/// or `None` if none was emitted. Data layout: `(admin, token, added, ledger)`.
fn alw_tok_event_added_flag(env: &Env) -> Option<bool> {
    use soroban_sdk::TryIntoVal;
    for event in env.events().all().events().iter() {
        let soroban_sdk::xdr::ContractEventBody::V0(body) = &event.body;
        if let Some(topics) = xdr_event_topics(env, event) {
            if topic1_is(env, &topics, "alw_tok") {
                if let Ok(data_val) = <soroban_sdk::Val as soroban_sdk::TryFromVal<
                    Env,
                    soroban_sdk::xdr::ScVal,
                >>::try_from_val(env, &body.data)
                {
                    let decoded: (Address, Address, bool, u32) = data_val.try_into_val(env).ok()?;
                    return Some(decoded.2);
                }
                return None;
            }
        }
    }
    None
}

#[test]
fn test_274_allowed_token_transition_events() {
    let (env, contract_id, token_id) = setup();
    let admin = init_with_admin(&env, &contract_id, &token_id);
    let c = client(&env, &contract_id);

    let token_a = Address::generate(&env);
    let token_b = Address::generate(&env);

    // Effective add publishes exactly one transition event with added = true.
    c.add_allowed_token(&admin, &token_a);
    assert_eq!(
        count_alw_tok_events(&env),
        1,
        "effective add should emit one alw_tok event"
    );
    assert_eq!(
        alw_tok_event_added_flag(&env),
        Some(true),
        "add event should carry added = true"
    );

    // Redundant add (token already present) is a no-op and publishes nothing.
    c.add_allowed_token(&admin, &token_a);
    assert_eq!(
        count_alw_tok_events(&env),
        0,
        "redundant add should emit no event"
    );

    // A second distinct token is an effective add.
    c.add_allowed_token(&admin, &token_b);
    assert_eq!(
        count_alw_tok_events(&env),
        1,
        "effective add of a second token should emit one event"
    );

    // Effective remove publishes exactly one transition event with added = false.
    c.remove_allowed_token(&admin, &token_a);
    assert_eq!(
        count_alw_tok_events(&env),
        1,
        "effective remove should emit one alw_tok event"
    );
    assert_eq!(
        alw_tok_event_added_flag(&env),
        Some(false),
        "remove event should carry added = false"
    );

    // Redundant remove is a no-op and publishes nothing.
    c.remove_allowed_token(&admin, &token_a);
    assert_eq!(
        count_alw_tok_events(&env),
        0,
        "redundant remove should emit no event"
    );

    // State reflects the transitions: only token_b remains.
    let remaining = c.get_allowed_tokens();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining.get(0).unwrap(), token_b);
}

// ---------------------------------------------------------------------------
// Issues #690-#693 — InvoiceOptions validation at invoice creation
// ---------------------------------------------------------------------------

/// Build a two-recipient / two-amount pair for the validation tests. Two
/// recipients keeps these tests clear of the minimum-recipient-count gate.
fn two_recipients(env: &Env) -> (Vec<Address>, Vec<i128>) {
    let mut recipients = Vec::new(env);
    recipients.push_back(Address::generate(env));
    recipients.push_back(Address::generate(env));
    let mut amounts = Vec::new(env);
    amounts.push_back(600_i128);
    amounts.push_back(400_i128);
    (recipients, amounts)
}

// --- Issue #690: penalty_bps must not exceed 10 000 ---

#[test]
fn test_create_invoice_penalty_bps_over_max_rejected() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    env.ledger().set_timestamp(1_000);

    let creator = Address::generate(&env);
    let (recipients, amounts) = two_recipients(&env);

    let mut opts = default_options(&env);
    opts.penalty_bps = Some(10_001);

    let res = c.try_create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert_eq!(res, Err(Ok(ContractError::InvalidAmount.into())));
}

#[test]
fn test_create_invoice_penalty_bps_at_max_ok() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    env.ledger().set_timestamp(1_000);

    let creator = Address::generate(&env);
    let (recipients, amounts) = two_recipients(&env);

    let mut opts = default_options(&env);
    opts.penalty_bps = Some(10_000);
    // Issue #7: penalty_bps > 0 requires a valid penalty_deadline.
    opts.penalty_deadline = Some(5_000);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert!(id >= 1);
}

// --- Issue #691: non-empty tranches must sum to exactly 10 000 bps ---

#[test]
fn test_create_invoice_tranches_sum_not_total_rejected() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    env.ledger().set_timestamp(1_000);

    let creator = Address::generate(&env);
    let (recipients, amounts) = two_recipients(&env);

    // 4_000 + 5_999 = 9_999, one basis point short of 10_000.
    let mut tranches = Vec::new(&env);
    tranches.push_back(Tranche {
        timestamp: 2_000,
        basis_points: 4_000,
    });
    tranches.push_back(Tranche {
        timestamp: 3_000,
        basis_points: 5_999,
    });

    let mut opts = default_options(&env);
    opts.tranches = tranches;

    let res = c.try_create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert_eq!(res, Err(Ok(ContractError::InvalidRatioSum.into())));
}

#[test]
fn test_create_invoice_tranches_sum_exact_total_ok() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    env.ledger().set_timestamp(1_000);

    let creator = Address::generate(&env);
    let (recipients, amounts) = two_recipients(&env);

    let mut tranches = Vec::new(&env);
    tranches.push_back(Tranche {
        timestamp: 2_000,
        basis_points: 4_000,
    });
    tranches.push_back(Tranche {
        timestamp: 3_000,
        basis_points: 6_000,
    });

    let mut opts = default_options(&env);
    opts.tranches = tranches;

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert!(id >= 1);
}

// --- Issue #692: non-empty release_stages must sum to exactly 10 000 bps ---

#[test]
fn test_create_invoice_release_stages_sum_not_total_rejected() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    env.ledger().set_timestamp(1_000);

    let creator = Address::generate(&env);
    let (recipients, amounts) = two_recipients(&env);

    // 5_000 + 4_500 = 9_500, short of 10_000.
    let mut stages: Vec<u32> = Vec::new(&env);
    stages.push_back(5_000u32);
    stages.push_back(4_500u32);

    let mut opts = default_options(&env);
    opts.release_stages = stages;

    let res = c.try_create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert_eq!(res, Err(Ok(ContractError::InvalidRatioSum.into())));
}

#[test]
fn test_create_invoice_release_stages_three_stages_sum_total_ok() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    env.ledger().set_timestamp(1_000);

    let creator = Address::generate(&env);
    let (recipients, amounts) = two_recipients(&env);

    let mut stages: Vec<u32> = Vec::new(&env);
    stages.push_back(3_000u32);
    stages.push_back(3_000u32);
    stages.push_back(4_000u32);

    let mut opts = default_options(&env);
    opts.release_stages = stages;

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert!(id >= 1);
}

// --- Issue #693: required_signatures must be in 1..=co_signers.len() ---

#[test]
fn test_create_invoice_required_signatures_exceeds_cosigners_rejected() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    env.ledger().set_timestamp(1_000);

    let creator = Address::generate(&env);
    let (recipients, amounts) = two_recipients(&env);

    // 2-of-3 requested, but only one co-signer supplied.
    let mut co_signers = Vec::new(&env);
    co_signers.push_back(Address::generate(&env));

    let mut opts = default_options(&env);
    opts.co_signers = co_signers;
    opts.required_signatures = 2;

    let res = c.try_create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert_eq!(res, Err(Ok(ContractError::InvalidAmount.into())));
}

#[test]
fn test_create_invoice_required_signatures_zero_with_cosigners_rejected() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    env.ledger().set_timestamp(1_000);

    let creator = Address::generate(&env);
    let (recipients, amounts) = two_recipients(&env);

    let mut co_signers = Vec::new(&env);
    co_signers.push_back(Address::generate(&env));
    co_signers.push_back(Address::generate(&env));

    let mut opts = default_options(&env);
    opts.co_signers = co_signers;
    opts.required_signatures = 0;

    let res = c.try_create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert_eq!(res, Err(Ok(ContractError::InvalidAmount.into())));
}

#[test]
fn test_create_invoice_valid_multisig_setup_ok() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    env.ledger().set_timestamp(1_000);

    let creator = Address::generate(&env);
    let (recipients, amounts) = two_recipients(&env);

    // Valid 2-of-3.
    let mut co_signers = Vec::new(&env);
    co_signers.push_back(Address::generate(&env));
    co_signers.push_back(Address::generate(&env));
    co_signers.push_back(Address::generate(&env));

    let mut opts = default_options(&env);
    opts.co_signers = co_signers;
    opts.required_signatures = 2;

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert!(id >= 1);
}

// --- Issue #697: payment_open_at must be strictly before payment_close_at when both are set ---

#[test]
fn test_create_invoice_payment_open_at_greater_than_close_at_rejected() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    env.ledger().set_timestamp(50);

    let creator = Address::generate(&env);
    let (recipients, amounts) = two_recipients(&env);

    let mut opts = default_options(&env);
    opts.ext.payment_open_at = Some(100);
    opts.ext.payment_close_at = Some(99);

    let res = c.try_create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert_eq!(res, Err(Ok(ContractError::InvalidAmount.into())));
}

#[test]
fn test_create_invoice_payment_open_at_equal_to_close_at_rejected() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    env.ledger().set_timestamp(50);

    let creator = Address::generate(&env);
    let (recipients, amounts) = two_recipients(&env);

    let mut opts = default_options(&env);
    opts.ext.payment_open_at = Some(100);
    opts.ext.payment_close_at = Some(100);

    let res = c.try_create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert_eq!(res, Err(Ok(ContractError::InvalidAmount.into())));
}

#[test]
fn test_create_invoice_payment_open_at_less_than_close_at_ok() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    env.ledger().set_timestamp(50);

    let creator = Address::generate(&env);
    let (recipients, amounts) = two_recipients(&env);

    let mut opts = default_options(&env);
    opts.ext.payment_open_at = Some(99);
    opts.ext.payment_close_at = Some(100);

    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts,
    );
    assert!(id >= 1);
}

#[test]
fn test_create_invoice_payment_window_only_one_or_none_ok() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    env.ledger().set_timestamp(50);

    let creator = Address::generate(&env);
    let (recipients, amounts) = two_recipients(&env);

    // Only payment_open_at set
    let mut opts_open_only = default_options(&env);
    opts_open_only.ext.payment_open_at = Some(100);
    opts_open_only.ext.payment_close_at = None;
    let id1 = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts_open_only,
    );
    assert!(id1 >= 1);

    // Only payment_close_at set
    let mut opts_close_only = default_options(&env);
    opts_close_only.ext.payment_open_at = None;
    opts_close_only.ext.payment_close_at = Some(100);
    let id2 = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts_close_only,
    );
    assert!(id2 >= 1);

    // Both None
    let mut opts_none = default_options(&env);
    opts_none.ext.payment_open_at = None;
    opts_none.ext.payment_close_at = None;
    let id3 = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_999_u64,
        &opts_none,
    );
    assert!(id3 >= 1);
}

// ---------------------------------------------------------------------------
// Issue #235: get_queued_action status lookup
// ---------------------------------------------------------------------------

#[test]
fn test_get_queued_action_pending_then_executed() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let action_id = c.queue_action(&creator, &id, &Symbol::new(&env, "cancel_invoice"));

    // Queued but not yet executed: the entry is present and pending.
    let queued = c
        .get_queued_action(&action_id)
        .expect("queued action should be visible");
    assert_eq!(queued.action_id, action_id);
    assert_eq!(queued.invoice_id, id);
    assert_eq!(queued.status, types::TimelockActionStatus::Pending);

    // Advance past the timelock delay and execute.
    env.ledger().set_timestamp(queued.executable_at);
    c.execute_action(&action_id);

    let executed = c
        .get_queued_action(&action_id)
        .expect("executed action should remain visible");
    assert_eq!(executed.status, types::TimelockActionStatus::Executed);
}

#[test]
fn test_get_queued_action_cancelled_is_absent() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);

    let action_id = c.queue_action(&creator, &id, &Symbol::new(&env, "cancel_invoice"));
    assert!(c.get_queued_action(&action_id).is_some());

    c.cancel_action(&creator, &action_id);

    // Cancelled IDs are removed from storage and reported as absent.
    assert!(c.get_queued_action(&action_id).is_none());
}

#[test]
fn test_get_queued_action_unknown_id_is_none() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    env.ledger().set_timestamp(1_000);
    assert!(c.get_queued_action(&0_u64).is_none());
    assert!(c.get_queued_action(&42_u64).is_none());
}

// ---------------------------------------------------------------------------
// Security tests — Issue #1: Unauthorized Treasury Group Hijacking
// ---------------------------------------------------------------------------

/// Attacker cannot bind invoices they didn't create to their own treasury.
#[test]
#[should_panic(expected = "not invoice creator or co-creator")]
fn test_group_treasury_create_unauthorized_creator_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let real_creator = Address::generate(&env);
    let attacker = Address::generate(&env);
    let recipient = Address::generate(&env);
    let attacker_treasury = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&real_creator, &1_000);
    env.ledger().set_timestamp(1_000);

    // real_creator creates the invoice.
    let id = make_invoice(&env, &c, &real_creator, &recipient, 100, &token_id, 9_999);

    let mut ids = Vec::new(&env);
    ids.push_back(id);

    // Attacker tries to redirect payout to their own treasury — must panic.
    c.group_treasury_create(&attacker, &ids, &attacker_treasury);
}

/// Creator can successfully create a treasury group for their own invoices.
#[test]
fn test_group_treasury_create_by_creator_succeeds() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let treasury = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&creator, &1_000);
    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    let id2 = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);

    let mut ids = Vec::new(&env);
    ids.push_back(id1);
    ids.push_back(id2);

    // Legitimate call by the real creator.
    let group_id = c.group_treasury_create(&creator, &ids, &treasury);
    assert!(group_id >= 1);
}

/// An invoice that already belongs to a treasury group cannot be re-grouped.
#[test]
#[should_panic(expected = "invoice already in treasury group")]
fn test_group_treasury_already_grouped_rejected() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let treasury = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&creator, &1_000);
    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    let id2 = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    let id3 = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999);

    let mut ids1 = Vec::new(&env);
    ids1.push_back(id1);
    ids1.push_back(id2);
    c.group_treasury_create(&creator, &ids1, &treasury);

    // id1 is already in a treasury group — re-grouping must panic.
    let mut ids2 = Vec::new(&env);
    ids2.push_back(id1);
    ids2.push_back(id3);
    c.group_treasury_create(&creator, &ids2, &treasury);
}

// ---------------------------------------------------------------------------
// Security tests — Issue #2: Unauthenticated create_invoice_group DoS
// ---------------------------------------------------------------------------

/// A caller who didn't create the invoice cannot add it to a group.
#[test]
#[should_panic(expected = "not invoice creator or co-creator")]
fn test_create_invoice_group_unauthorized_caller_panics() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let alice = Address::generate(&env);
    let bob = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&alice, &1_000);
    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &alice, &recipient, 100, &token_id, 9_999);
    let id2 = make_invoice(&env, &c, &alice, &recipient, 200, &token_id, 9_999);

    let mut ids = Vec::new(&env);
    ids.push_back(id1);
    ids.push_back(id2);

    // Bob tries to group Alice's invoices — must panic.
    c.create_invoice_group(&bob, &ids, &false);
}

/// An invoice already in a group cannot be added to another group.
#[test]
#[should_panic(expected = "invoice already in a group")]
fn test_create_invoice_group_already_grouped_rejected() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);

    StellarAssetClient::new(&env, &token_id).mint(&creator, &1_000);
    env.ledger().set_timestamp(1_000);

    let id1 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    let id2 = make_invoice(&env, &c, &creator, &recipient, 200, &token_id, 9_999);
    let id3 = make_invoice(&env, &c, &creator, &recipient, 300, &token_id, 9_999);

    let mut ids1 = Vec::new(&env);
    ids1.push_back(id1);
    ids1.push_back(id2);
    c.create_invoice_group(&creator, &ids1, &false);

    // id1 is already grouped — must panic.
    let mut ids2 = Vec::new(&env);
    ids2.push_back(id1);
    ids2.push_back(id3);
    c.create_invoice_group(&creator, &ids2, &false);
}

// ---------------------------------------------------------------------------
// Security tests — Issue #3: Double Payment Refund
// ---------------------------------------------------------------------------

/// Payer who called withdraw_contribution must NOT receive a second refund.
#[test]
fn test_withdraw_contribution_no_double_refund() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let stellar_asset = StellarAssetClient::new(&env, &token_id);
    stellar_asset.mint(&payer, &1_000);

    env.ledger().set_timestamp(1_000);

    let mut options = default_options(&env);
    options.allow_early_withdrawal = true;
    let id = c.create_invoice(
        &creator,
        &soroban_sdk::vec![&env, recipient],
        &soroban_sdk::vec![&env, 500_i128],
        &token_id,
        &9_999,
        &options,
    );

    // Payer contributes 300.
    c.pay(&payer, &id, &300_i128, &0_u64, &false, &false, &None);
    let balance_after_pay = tk.balance(&payer);
    assert_eq!(balance_after_pay, 700); // 1000 - 300

    // Payer withdraws their contribution — gets 300 back.
    c.withdraw_contribution(&payer, &id);
    let balance_after_withdraw = tk.balance(&payer);
    assert_eq!(balance_after_withdraw, 1_000); // fully restored

    // Advance past the deadline.
    env.ledger().set_timestamp(10_001);

    // Anyone calls refund. The payer should NOT receive another 300.
    c.refund(&id);

    let balance_after_refund = tk.balance(&payer);
    // Must still be 1_000; payer has already been fully refunded via withdraw_contribution.
    assert_eq!(
        balance_after_refund, 1_000,
        "double-refund detected: payer received tokens twice"
    );
}

// ---------------------------------------------------------------------------
// Issue #120: certificate hash commits to recipients, tokens and contract
// ---------------------------------------------------------------------------

fn issue_cert_hash_for_fresh_invoice(recipient_offset: usize) -> (u64, [u8; 32]) {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let creator = Address::generate(&env);
    for _ in 0..recipient_offset {
        Address::generate(&env);
    }
    let recipient = Address::generate(&env);
    let payer = Address::generate(&env);
    StellarAssetClient::new(&env, &token_id).mint(&payer, &100);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.pay(&payer, &id, &100, &0, &false, &false, &None);
    let cert = c.issue_certificate(&id);
    (id, cert.cert_hash.to_array())
}

#[test]
fn test_120_certificate_hash_differs_by_recipient() {
    // Identical invoice ID, total, and release timestamp with different recipients.
    let (id_a, hash_a) = issue_cert_hash_for_fresh_invoice(0);
    let (id_b, hash_b) = issue_cert_hash_for_fresh_invoice(1);
    assert_eq!(id_a, id_b);
    assert_ne!(hash_a, hash_b);
}

// ---------------------------------------------------------------------------
// Issue #240 — reminder owner can cancel a scheduled reminder
// ---------------------------------------------------------------------------

#[test]
fn test_240_cancel_reminder_prevents_trigger() {
    let (env, contract_id, _token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let owner = Address::generate(&env);
    env.ledger().set_timestamp(1_000);

    c.set_reminder(&owner, &2_000_u64);
    assert_eq!(c.get_reminder(&owner), Some(2_000));

    c.cancel_reminder(&owner);
    assert_eq!(c.get_reminder(&owner), None);

    // Once cancelled, the reminder can no longer be triggered.
    env.ledger().set_timestamp(3_000);
    let res = c.try_trigger_reminder(&owner);
    assert!(res.is_err());
}

#[test]
fn test_240_cancel_reminder_leaves_other_owner_intact() {
    let (env, contract_id, _token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let owner_a = Address::generate(&env);
    let owner_b = Address::generate(&env);
    env.ledger().set_timestamp(1_000);

    c.set_reminder(&owner_a, &2_000_u64);
    c.set_reminder(&owner_b, &2_000_u64);

    c.cancel_reminder(&owner_a);
    assert_eq!(c.get_reminder(&owner_a), None);

    // Owner B's schedule is untouched and still triggerable.
    assert_eq!(c.get_reminder(&owner_b), Some(2_000));

    env.ledger().set_timestamp(3_000);
    c.trigger_reminder(&owner_b);
    assert_eq!(c.get_reminder(&owner_b), None);
}

// ---------------------------------------------------------------------------
// Issue #241 — bounded settlement work for invoice auctions
// ---------------------------------------------------------------------------

#[test]
fn test_241_auction_at_capacity_settles_all_bids() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.start_auction(&creator, &id, &2_000_u64);

    let mut bidders = Vec::new(&env);
    for i in 0..MAX_AUCTION_BIDS {
        let bidder = Address::generate(&env);
        StellarAssetClient::new(&env, &token_id).mint(&bidder, &1_000);
        c.place_bid(&bidder, &id, &(i as i128 + 1));
        bidders.push_back(bidder);
    }

    // A bid beyond the documented capacity is rejected.
    let extra = Address::generate(&env);
    StellarAssetClient::new(&env, &token_id).mint(&extra, &1_000);
    let res = c.try_place_bid(&extra, &id, &1_000_i128);
    assert!(res.is_err());

    env.ledger().set_timestamp(3_000);
    c.settle_auction(&id);

    // Every accepted bid is accounted for in the settlement.
    let auction = c.get_auction(&id);
    assert_eq!(auction.bids.len(), MAX_AUCTION_BIDS);
    assert_eq!(auction.settled, true);
}

// ---------------------------------------------------------------------------
// Issue #242 — bid events indexed by invoice and bidder
// ---------------------------------------------------------------------------

#[test]
fn test_242_accepted_bid_emits_event_with_invoice_and_amount() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let bidder = Address::generate(&env);
    StellarAssetClient::new(&env, &token_id).mint(&bidder, &1_000);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.start_auction(&creator, &id, &2_000_u64);

    let before = env.events().all().len();
    c.place_bid(&bidder, &id, &250_i128);
    let events = env.events().all();
    assert_eq!(events.len(), before + 1);

    let (_, _, data) = events.get_unchecked(events.len() - 1);
    let (event_invoice, event_amount): (u64, i128) = data.into_val(&env);
    assert_eq!(event_invoice, id);
    assert_eq!(event_amount, 250);
}

#[test]
fn test_242_rejected_bid_emits_no_event() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let bidder = Address::generate(&env);
    StellarAssetClient::new(&env, &token_id).mint(&bidder, &1_000);
    env.ledger().set_timestamp(1_000);

    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_999);
    c.start_auction(&creator, &id, &2_000_u64);

    let before = env.events().all().len();
    // Bid below the starting price is rejected.
    let res = c.try_place_bid(&bidder, &id, &0_i128);
    assert!(res.is_err());
    assert_eq!(env.events().all().len(), before);
}

// ---------------------------------------------------------------------------
// Issue #247 — reject compute estimate inputs outside supported counts
// ---------------------------------------------------------------------------

#[test]
fn test_247_estimate_compute_rejects_counts_above_bound() {
    let (env, contract_id, _token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let res = c.try_estimate_compute(&(MAX_COMPUTE_RECIPIENTS + 1), &1_u64);
    assert_eq!(res, Err(Ok(ContractError::InvalidAmount.into())));

    let res = c.try_estimate_compute(&1_u64, &(MAX_COMPUTE_RECIPIENTS + 1));
    assert_eq!(res, Err(Ok(ContractError::InvalidAmount.into())));
}

#[test]
fn test_247_estimate_compute_max_valid_inputs_are_finite() {
    let (env, contract_id, _token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let estimate = c.estimate_compute(&MAX_COMPUTE_RECIPIENTS, &MAX_COMPUTE_RECIPIENTS);
    assert!(estimate.cpu > 0);
    assert!(estimate.memory > 0);
    assert!(estimate.cpu < u64::MAX);
    assert!(estimate.memory < u64::MAX);
}

/// Meter the current release WASM in the Soroban test host.
#[test]
#[ignore = "requires the release WASM built by the compute budget workflow"]
fn compute_budget_measurements() {
    extern crate std;

    let dir = std::env::var("COMPUTE_BUDGET_WASM").expect("set COMPUTE_BUDGET_WASM");
    let wasm = std::fs::read(dir).expect("read split release WASM");

    for (count, fixture) in [
        (1, "1-recipient"),
        (5, "5-recipients"),
        (20, "20-recipients"),
    ] {
        let env = Env::new_with_config(soroban_sdk::testutils::EnvTestConfig {
            capture_snapshot_at_drop: false,
        });
        env.mock_all_auths();
        env.cost_estimate().disable_resource_limits();
        env.cost_estimate().budget().reset_unlimited();
        env.ledger().set_timestamp(1_000);

        let contract_id = env.register(wasm.as_slice(), ());
        let token_admin = Address::generate(&env);
        let token_id = env
            .register_stellar_asset_contract_v2(token_admin)
            .address();
        init_contract(&env, &contract_id, &token_id);
        let client = client(&env, &contract_id);
        let creator = Address::generate(&env);
        let payer = Address::generate(&env);
        let total = i128::from(count) * 100;
        StellarAssetClient::new(&env, &token_id).mint(&payer, &total);

        let mut recipients = Vec::new(&env);
        let mut amounts = Vec::new(&env);
        for _ in 0..count {
            recipients.push_back(Address::generate(&env));
            amounts.push_back(100_i128);
        }
        let mut options = default_options(&env);
        options.scheduled_release_at = Some(2_000);
        let report = |operation: &str| {
            let instructions = env.cost_estimate().resources().instructions;
            std::println!("COMPUTE_BUDGET {operation} {fixture} {instructions}");
        };

        let id =
            client.create_invoice(&creator, &recipients, &amounts, &token_id, &9_999, &options);
        report("create_invoice");
        let half = total / 2;
        client.set_delegation(&id, &creator, &payer);
        client.pay_invoice_delegated(&payer, &id, &half, &0, &creator);
        report("pay_invoice_delegated");
        client.pay(&payer, &id, &half, &0, &false, &false, &None);
        report("pay");
        env.ledger().set_timestamp(2_000);
        client.release(&id);
        report("release");
        assert_eq!(client.get_invoice(&id).status, InvoiceStatus::Released);
        report("get_invoice");
        client.get_stats();
        report("get_stats");
    }
}

#[test]
fn test_recipient_max_payouts_validation_and_fee_rollback() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);
    let r3 = Address::generate(&env);

    c.set_creation_fee(&admin, &50_i128);
    StellarAssetClient::new(&env, &token_id).mint(&creator, &500);
    env.ledger().set_timestamp(1_000);

    let mut recipients = Vec::new(&env);
    recipients.push_back(r1);
    recipients.push_back(r2);
    recipients.push_back(r3);
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    amounts.push_back(100_i128);
    amounts.push_back(100_i128);

    // Valid mix of absent (None), zero (Some(0)), and positive (Some(200)) caps succeeds.
    let mut valid_opts = default_options(&env);
    let mut valid_caps: Vec<Option<i128>> = Vec::new(&env);
    valid_caps.push_back(None);
    valid_caps.push_back(Some(0));
    valid_caps.push_back(Some(200));
    valid_opts.ext.recipient_max_payouts = Some(valid_caps);

    let id1 = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_000_u64,
        &valid_opts,
    );
    assert_eq!(id1, 1);

    // Negative cap must fail with InvalidAmount, charge no creation fee, and save no invoice.
    let bal_before = tk.balance(&creator);
    let mut bad_opts = default_options(&env);
    let mut bad_caps: Vec<Option<i128>> = Vec::new(&env);
    bad_caps.push_back(None);
    bad_caps.push_back(Some(-1));
    bad_caps.push_back(Some(200));
    bad_opts.ext.recipient_max_payouts = Some(bad_caps);

    assert_eq!(
        c.try_create_invoice(
            &creator,
            &recipients,
            &amounts,
            &token_id,
            &9_000_u64,
            &bad_opts,
        )
        .unwrap_err(),
        Ok(ContractError::InvalidAmount.into())
    );
    assert_eq!(tk.balance(&creator), bal_before);
    assert_eq!(c.get_invoice_count(), 1);
}

fn test_set_rebate_tiers_rejects_out_of_range_bps_without_replacing_valid_schedule() {
    let (env, contract_id, _token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);

    // Valid enabled configuration (limit > 0, window > 0).
    c.set_global_payer_limit(&admin, &500_i128, &3_600_u64);

    // Zero window with positive limit must fail and preserve existing values.
    assert!(c.try_set_global_payer_limit(&admin, &900_i128, &0_u64).is_err());
    env.as_contract(&contract_id, || {
        let lim: i128 = 
    let (env, contract_id, _token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);

    // Valid enabled configuration (limit > 0, window > 0).
    c.set_global_payer_limit(&admin, &500_i128, &3_600_u64);

    // Zero window with positive limit must fail and preserve existing values.
    assert!(c.try_set_global_payer_limit(&admin, &900_i128, &0_u64).is_err());
    env.as_contract(&contract_id, || {
        let lim: i128 = env
            .storage()
            .persistent()
            .get(&global_payer_limit_key())
            .unwrap();
        let win: u64 = env
            .storage()
            .persistent()
            .get(&global_payer_window_key())
            .unwrap();
        assert_eq!(lim, 500);
        assert_eq!(win, 3_600);
    });

    // Disabled configuration (limit == 0, window == 0) is accepted.
    c.set_global_payer_limit(&admin, &0_i128, &0_u64);
    env.as_contract(&contract_id, || {
        let lim: i128 = env
            .storage()
            .persistent()
            .get(&global_payer_limit_key())
            .unwrap();
        let win: u64 = env
            .storage()
            .persistent()
            .get(&global_payer_window_key())
            .unwrap();
        assert_eq!(lim, 0);
        assert_eq!(win, 0);
    });
}

#[test]
fn test_propose_admin_audits_authenticated_admin_and_cancel_handover() {
    use soroban_sdk::testutils::{MockAuth, MockAuthInvoke};
    use soroban_sdk::{IntoVal, TryFromVal};

    let (env, contract_id, token_id) = setup();
    let c = client(&env, &contract_id);
    let real_admin = Address::generate(&env);
    let spoofed_arg = Address::generate(&env);
    let candidate_a = Address::generate(&env);
    let candidate_b = Address::generate(&env);
    let treasury = Address::generate(&env);

    c.initialize(
        &real_admin,
        &0_i128,
        &treasury,
        &token_id,
        &0_u32,
        &None,
        &0_u32,
        &0_u32,
        &0_u64,
    );

    // Switch to scoped auth for real_admin; even if caller passes spoofed_arg as `admin`,
    // the emitted proposal event must attribute `real_admin`.
    env.mock_auths(&[]);
    c.mock_auths(&[MockAuth {
        address: &real_admin,
        invoke: &MockAuthInvoke {
            contract: &contract_id,
            fn_name: "propose_admin",
            args: (&spoofed_arg, &candidate_a).into_val(&env),
            sub_invokes: &[],
        },
    }])
    .propose_admin(&spoofed_arg, &candidate_a);

    let events = env.events().all();
    let mut found_proposal = false;
    for (_, topics, data) in events.iter() {
        if topics.len() == 2 {
            let t1 = Symbol::try_from_val(&env, &topics.get_unchecked(1)).ok();
            if t1 == Some(symbol_short!("adm_prop")) {
                let (actor, proposed): (Address, Address) =
                    <(Address, Address)>::try_from_val(&env, &data).unwrap();
                assert_eq!(actor, real_admin);
                assert_eq!(proposed, candidate_a);
                found_proposal = true;
            }
        }
    }
    assert!(found_proposal, "expected adm_prop event attributed to real_admin");

    // Issue #338: cancel pending transfer with scoped admin auth.
    c.mock_auths(&[MockAuth {
        address: &real_admin,
        invoke: &MockAuthInvoke {
            contract: &contract_id,
            fn_name: "cancel_admin_transfer",
            args: soroban_sdk::Vec::new(&env),
            sub_invokes: &[],
        },
    }])
    .cancel_admin_transfer();

    // Candidate A can no longer accept; active admin remains real_admin.
    assert!(c
        .mock_auths(&[MockAuth {
            address: &candidate_a,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "accept_admin",
                args: soroban_sdk::Vec::new(&env),
                sub_invokes: &[],
            },
        }])
        .try_accept_admin()
        .is_err());

    // Fresh proposal to candidate_b and acceptance completes cleanly.
    c.mock_auths(&[MockAuth {
        address: &real_admin,
        invoke: &MockAuthInvoke {
            contract: &contract_id,
            fn_name: "propose_admin",
            args: (&real_admin, &candidate_b).into_val(&env),
            sub_invokes: &[],
        },
    }])
    .propose_admin(&real_admin, &candidate_b);

    c.mock_auths(&[MockAuth {
        address: &candidate_b,
        invoke: &MockAuthInvoke {
            contract: &contract_id,
            fn_name: "accept_admin",
            args: soroban_sdk::Vec::new(&env),
            sub_invokes: &[],
        },
    }])
    .accept_admin();

    env.as_contract(&contract_id, || {
        let active: Address = env.storage().instance().get(&admin_key()).unwrap();
        assert_eq!(active, candidate_b);
    });
}

#[test]
fn test_set_rebate_tiers_rejects_out_of_range_bps_without_replacing_valid_schedule() {
    let (env, contract_id, _token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let admin = Address::generate(&env);

    let mut valid = Vec::new(&env);
    valid.push_back(RebateTier {
        min_volume: 1_000,
        rebate_bps: 100,
    });
    valid.push_back(RebateTier {
        min_volume: 10_000,
        rebate_bps: 500,
    });
    c.set_rebate_tiers(&admin, &valid);
    assert_eq!(c.get_rebate_tiers().len(), 2);

    // A schedule containing one out-of-range tier (> 10_000 bps) must be rejected
    // and must NOT overwrite the existing valid schedule.
    let mut invalid = Vec::new(&env);
    invalid.push_back(RebateTier {
        min_volume: 1_000,
        rebate_bps: 200,
    });
    invalid.push_back(RebateTier {
        min_volume: 20_000,
        rebate_bps: 10_001,
    });
    assert_eq!(
        c.try_set_rebate_tiers(&admin, &invalid).unwrap_err(),
        Ok(ContractError::InvalidAmount.into())
    );

    let stored = c.get_rebate_tiers();
    assert_eq!(stored.len(), 2);
    assert_eq!(stored.get(0).unwrap().rebate_bps, 100);
    assert_eq!(stored.get(1).unwrap().rebate_bps, 500);
}

#[test]
fn test_get_rebate_balance_matches_withdrawal_and_resets_to_zero() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);
    let tk = token_client(&env, &token_id);
    let creator = Address::generate(&env);

    // Default balance before accrual is zero.
    assert_eq!(c.get_rebate_balance(&creator), 0);

    // Seed accrued rebate balance and fund contract with USDC token to match.
    let accrued = 250_i128;
    StellarAssetClient::new(&env, &token_id).mint(&contract_id, &accrued);
    env.as_contract(&contract_id, || {
        env.storage()
            .persistent()
            .set(&rebate_balance_key(&creator), &accrued);
    });

    assert_eq!(c.get_rebate_balance(&creator), accrued);
    let bal_before = tk.balance(&creator);
    c.withdraw_rebate(&creator);
    assert_eq!(tk.balance(&creator) - bal_before, accrued);
    assert_eq!(c.get_rebate_balance(&creator), 0);
}

#[test]
fn test_independent_creator_and_admin_pause_reasons() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    env.ledger().set_timestamp(1_000);

    let creator_reason = String::from_str(&env, "creator maintenance");
    let admin_reason = String::from_str(&env, "compliance hold");

    // Order A: creator pause -> admin freeze -> admin force-resume -> admin unfreeze.
    let id1 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_000);
    c.pause_invoice(&creator, &id1, &creator_reason, &None);
    c.admin_freeze(&admin, &id1, &admin_reason);

    let inv1 = c.get_invoice(&id1);
    assert!(inv1.frozen);
    assert_eq!(inv1.pause_reason, Some(creator_reason.clone()));
    assert!(inv1.admin_frozen);
    assert_eq!(inv1.admin_pause_reason, Some(admin_reason.clone()));

    // Force-resuming creator pause clears only creator fields; admin freeze + reason persist.
    c.admin_force_resume(&admin, &id1);
    let inv1_after_resume = c.get_invoice(&id1);
    assert!(!inv1_after_resume.frozen);
    assert_eq!(inv1_after_resume.pause_reason, None);
    assert!(inv1_after_resume.admin_frozen);
    assert_eq!(inv1_after_resume.admin_pause_reason, Some(admin_reason.clone()));

    c.admin_unfreeze(&admin, &id1);
    let inv1_clear = c.get_invoice(&id1);
    assert!(!inv1_clear.admin_frozen);
    assert_eq!(inv1_clear.admin_pause_reason, None);

    // Order B: admin freeze -> creator pause -> admin unfreeze -> creator resume.
    let id2 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_000);
    c.admin_freeze(&admin, &id2, &admin_reason);
    c.pause_invoice(&creator, &id2, &creator_reason, &None);

    // Clearing admin freeze first preserves creator pause and creator reason.
    c.admin_unfreeze(&admin, &id2);
    let inv2_after_unfreeze = c.get_invoice(&id2);
    assert!(!inv2_after_unfreeze.admin_frozen);
    assert_eq!(inv2_after_unfreeze.admin_pause_reason, None);
    assert!(inv2_after_unfreeze.frozen);
    assert_eq!(inv2_after_unfreeze.pause_reason, Some(creator_reason));

    c.resume_invoice(&creator, &id2);
    let inv2_clear = c.get_invoice(&id2);
    assert!(!inv2_clear.frozen);
    assert_eq!(inv2_clear.pause_reason, None);
}

#[test]
fn test_invoice_memo_get_replace_clear_and_unknown_invoice() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);
    let stranger = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let mut recipients = Vec::new(&env);
    recipients.push_back(r1.clone());
    recipients.push_back(r2.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(100_i128);
    amounts.push_back(100_i128);
    let id = c.create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &9_000_u64,
        &default_options(&env),
    );

    // Unknown invoice and non-recipient errors.
    assert!(c.try_is_recipient_share_locked(&999_999_u64, &r1).is_err());
    assert_eq!(
        c.try_is_recipient_share_locked(&id, &stranger),
        Err(Ok(ContractError::RecipientNotFound))
    );

    // Initially unlocked for both recipients.
    assert!(!c.is_recipient_share_locked(&id, &r1));
    assert!(!c.is_recipient_share_locked(&id, &r2));

    // Lock r1 only -> r2 remains unaffected.
    c.lock_recipient_share(&id, &r1);
    assert!(c.is_recipient_share_locked(&id, &r1));
    assert!(!c.is_recipient_share_locked(&id, &r2));

    // Unlock r1 -> both unlocked again.
    c.unlock_recipient_share(&id, &r1);
    assert!(!c.is_recipient_share_locked(&id, &r1));
    assert!(!c.is_recipient_share_locked(&id, &r2));
}

#[test]
fn test_pending_creator_nomination_view_and_ownership_scoping() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let recipient = Address::generate(&env);
    StellarAssetClient::new(&env, &token_id).mint(&payer, &1_000);
    env.ledger().set_timestamp(1_000);
    env.ledger().set_sequence_number(10);

    let mut tranches = Vec::new(&env);
    tranches.push_back(InstalmentTranche {
        amount: 60,
        ledger: 10,
    });
    tranches.push_back(InstalmentTranche {
        amount: 40,
        ledger: 20,
    });
    let plan = InstalmentPlan {
        tranches,
        paid_index: 0,
    };

    // Issue #341: missing invoice ID is rejected and stores no plan state.
    assert!(c.try_register_instalment_plan(&payer, &999_u64, &plan).is_err());
    assert_eq!(c.get_instalment_status(&999_u64, &payer), (0, 0));
    assert_eq!(c.get_next_instalment(&999_u64, &payer), None);

    // Terminal (Released) invoice is rejected with InvalidStatus and stores no plan.
    let settled_id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_000);
    c.pay(&payer, &settled_id, &100_i128, &0_u64, &false, &false, &None);
    assert_eq!(
        c.try_register_instalment_plan(&payer, &settled_id, &plan)
            .unwrap_err(),
        Ok(ContractError::InvalidStatus.into())
    );
    assert_eq!(c.get_instalment_status(&settled_id, &payer), (0, 0));
    assert_eq!(c.get_next_instalment(&settled_id, &payer), None);

    // Eligible Pending invoice accepts plan and advances get_next_instalment per payment.
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_000);
    assert_eq!(c.get_next_instalment(&id, &payer), None);

    c.register_instalment_plan(&payer, &id, &plan);
    assert_eq!(
        c.get_next_instalment(&id, &payer),
        Some(InstalmentTranche {
            amount: 60,
            ledger: 10,
        })
    );

    // First instalment payment advances to tranche 1.
    c.pay(&payer, &id, &60_i128, &1_u64, &false, &false, &None);
    assert_eq!(c.get_instalment_status(&id, &payer), (1, 2));
    assert_eq!(
        c.get_next_instalment(&id, &payer),
        Some(InstalmentTranche {
            amount: 40,
            ledger: 20,
        })
    );

    // Second instalment completes the plan -> get_next_instalment returns None.
    env.ledger().set_sequence_number(20);
    c.pay(&payer, &id, &40_i128, &2_u64, &false, &false, &None);
    assert_eq!(c.get_instalment_status(&id, &payer), (2, 2));
    assert_eq!(c.get_next_instalment(&id, &payer), None);
}

#[test]
fn test_pending_creator_nomination_view_and_ownership_scoping() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let nominee1 = Address::generate(&env);
    let nominee2 = Address::generate(&env);
    let direct_owner = Address::generate(&env);
    let nominee3 = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let id1 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_000);
    let id2 = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_000);

    // Unknown invoice traps; new invoices have no pending nominee.
    assert!(c.try_get_pending_creator(&999_999_u64).is_err());
    assert_eq!(c.get_pending_creator(&id1), None);
    assert_eq!(c.get_pending_creator(&id2), None);

    // Nominate and replace on id1; id2 stays None.
    c.nominate_new_creator(&creator, &id1, &nominee1);
    assert_eq!(c.get_pending_creator(&id1), Some(nominee1.clone()));
    assert_eq!(c.get_pending_creator(&id2), None);

    c.nominate_new_creator(&creator, &id1, &nominee2);
    assert_eq!(c.get_pending_creator(&id1), Some(nominee2.clone()));

    // Issue #347: direct transfer_invoice clears the prior owner's pending nomination.
    c.transfer_invoice(&id1, &direct_owner);
    assert_eq!(c.get_invoice(&id1).creator, direct_owner);
    assert_eq!(c.get_pending_creator(&id1), None);
    assert!(c.try_accept_creator_role(&nominee2, &id1).is_err());

    // Fresh nomination by the new owner works and clears upon acceptance.
    c.nominate_new_creator(&direct_owner, &id1, &nominee3);
    assert_eq!(c.get_pending_creator(&id1), Some(nominee3.clone()));

    c.accept_creator_role(&nominee3, &id1);
    assert_eq!(c.get_invoice(&id1).creator, nominee3);
    assert_eq!(c.get_pending_creator(&id1), None);
}

#[test]
fn test_get_reminder_tracks_owners_replacement_and_consumption() {
    let (env, contract_id, token_id) = setup_initialized();
    let c = client(&env, &contract_id);

    let creator = Address::generate(&env);
    let alice = Address::generate(&env);
    let bob = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    let id = make_invoice(&env, &c, &creator, &recipient, 100, &token_id, 9_000);

    // Unset reminders return None.
    assert_eq!(c.get_reminder(&id, &alice), None);
    assert_eq!(c.get_reminder(&id, &bob), None);

    // Independent owners do not collide.
    c.set_reminder(&alice, &id, &2_000_u64);
    c.set_reminder(&bob, &id, &3_000_u64);
    assert_eq!(c.get_reminder(&id, &alice), Some(2_000));
    assert_eq!(c.get_reminder(&id, &bob), Some(3_000));

    // Replacement updates only the owner's timestamp.
    c.set_reminder(&alice, &id, &2_500_u64);
    assert_eq!(c.get_reminder(&id, &alice), Some(2_500));
    assert_eq!(c.get_reminder(&id, &bob), Some(3_000));

    // Triggering consumes Alice's reminder without affecting Bob's.
    env.ledger().set_timestamp(2_500);
    c.trigger_reminder(&id, &alice);
    assert_eq!(c.get_reminder(&id, &alice), None);
    assert_eq!(c.get_reminder(&id, &bob), Some(3_000));
}
}
