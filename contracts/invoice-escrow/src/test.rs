#![cfg(test)]

extern crate std;

use crate::errors::Error;
use crate::types::EscrowStatus;
use crate::InvoiceEscrowContract;
use crate::InvoiceEscrowContractClient;
use soroban_sdk::testutils::{Address as _, Events, Ledger, LedgerInfo};
use soroban_sdk::{symbol_short, token, Address, Env, IntoVal, Val};

// ---------------------------------------------------------------------------
// Test helpers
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

/// Deploy the invoice-escrow contract and return (env, contract_id).
fn setup() -> (Env, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register_contract(None, InvoiceEscrowContract);
    (env, contract_id)
}

/// Deploy a minimal token (soroban test token) and mint `amount` to `to`.
fn create_token(env: &Env, admin: &Address) -> Address {
    let token_id = env.register_stellar_asset_contract_v2(admin.clone());
    token_id.address()
}

fn mint(env: &Env, token: &Address, admin: &Address, to: &Address, amount: i128) {
    let client = token::StellarAssetClient::new(env, token);
    client.mint(to, &amount);
    let _ = admin; // kept for clarity; mock_all_auths covers the mint auth
}

// ---------------------------------------------------------------------------
// initialize
// ---------------------------------------------------------------------------

#[test]
fn test_initialize_success() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin);
    assert_eq!(client.get_admin(), admin);
}

#[test]
fn test_initialize_twice_fails() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin);
    let result = client.try_initialize(&admin);
    assert_eq!(result, Err(Ok(Error::AlreadyInitialized)));
}

// ---------------------------------------------------------------------------
// transfer_admin — proposal step
// ---------------------------------------------------------------------------

#[test]
fn test_transfer_admin_sets_pending() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let new_admin = Address::generate(&env);

    client.initialize(&admin);
    client.transfer_admin(&new_admin);

    // Pending admin should be set; current admin unchanged.
    assert_eq!(client.get_pending_admin(), Some(new_admin.clone()));
    assert_eq!(client.get_admin(), admin);
}

#[test]
fn test_transfer_admin_not_initialized() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let new_admin = Address::generate(&env);

    let result = client.try_transfer_admin(&new_admin);
    assert_eq!(result, Err(Ok(Error::NotInitialized)));
}

#[test]
fn test_transfer_admin_replaces_pending() {
    // Calling transfer_admin twice replaces the first pending address.
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let first = Address::generate(&env);
    let second = Address::generate(&env);

    client.initialize(&admin);
    client.transfer_admin(&first);
    client.transfer_admin(&second);

    assert_eq!(client.get_pending_admin(), Some(second));
}

#[test]
fn test_transfer_admin_emits_event() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let new_admin = Address::generate(&env);

    client.initialize(&admin);
    client.transfer_admin(&new_admin);

    let events = env.events().all();
    // Find adm_prop event
    let found = events.events().iter().any(|event| {
        if let Some(topics) = xdr_event_topics(&env, event) {
            topics == (symbol_short!("escrow"), symbol_short!("adm_prop")).into_val(&env)
        } else {
            false
        }
    });
    assert!(found, "adm_prop event not emitted");
}

// ---------------------------------------------------------------------------
// accept_admin
// ---------------------------------------------------------------------------

#[test]
fn test_accept_admin_transfers_authority() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let new_admin = Address::generate(&env);

    client.initialize(&admin);
    client.transfer_admin(&new_admin);
    client.accept_admin();

    assert_eq!(client.get_admin(), new_admin);
    assert_eq!(client.get_pending_admin(), None);
}

#[test]
fn test_accept_admin_no_pending_fails() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin);
    let result = client.try_accept_admin();
    assert_eq!(result, Err(Ok(Error::NoPendingAdmin)));
}

#[test]
fn test_accept_admin_emits_event() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let new_admin = Address::generate(&env);

    client.initialize(&admin);
    client.transfer_admin(&new_admin);
    client.accept_admin();

    let events = env.events().all();
    let found = events.events().iter().any(|event| {
        if let Some(topics) = xdr_event_topics(&env, event) {
            topics == (symbol_short!("escrow"), symbol_short!("adm_acpt")).into_val(&env)
        } else {
            false
        }
    });
    assert!(found, "adm_acpt event not emitted");
}

// ---------------------------------------------------------------------------
// cancel_transfer
// ---------------------------------------------------------------------------

#[test]
fn test_cancel_transfer_clears_pending() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let new_admin = Address::generate(&env);

    client.initialize(&admin);
    client.transfer_admin(&new_admin);
    client.cancel_transfer();

    assert_eq!(client.get_pending_admin(), None);
    // Admin unchanged after cancel.
    assert_eq!(client.get_admin(), admin);
}

#[test]
fn test_cancel_transfer_no_pending_fails() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin);
    let result = client.try_cancel_transfer();
    assert_eq!(result, Err(Ok(Error::NoPendingAdmin)));
}

#[test]
fn test_cancel_transfer_emits_event() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let new_admin = Address::generate(&env);

    client.initialize(&admin);
    client.transfer_admin(&new_admin);
    client.cancel_transfer();

    let events = env.events().all();
    let found = events.events().iter().any(|event| {
        if let Some(topics) = xdr_event_topics(&env, event) {
            topics == (symbol_short!("escrow"), symbol_short!("adm_cncl")).into_val(&env)
        } else {
            false
        }
    });
    assert!(found, "adm_cncl event not emitted");
}

// ---------------------------------------------------------------------------
// Full admin transfer round-trip
// ---------------------------------------------------------------------------

#[test]
fn test_full_admin_transfer_round_trip() {
    use soroban_sdk::testutils::MockAuth;
    use soroban_sdk::testutils::MockAuthInvoke;
    use soroban_sdk::IntoVal;

    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let new_admin = Address::generate(&env);
    let third_admin = Address::generate(&env);

    client.initialize(&admin);

    // First transfer: propose → accept with the pending admin's scoped auth.
    client.transfer_admin(&new_admin);
    assert_eq!(client.get_pending_admin(), Some(new_admin.clone()));

    env.mock_auths(&[MockAuth {
        address: &new_admin,
        invoke: &MockAuthInvoke {
            contract: &contract_id,
            fn_name: "accept_admin",
            args: ().into_val(&env),
            sub_invokes: &[],
        },
    }]);
    client.accept_admin();
    assert_eq!(client.get_admin(), new_admin);

    // Second transfer: propose → cancel → re-propose different address → accept
    client.transfer_admin(&admin); // propose old admin back
    client.cancel_transfer(); // cancel it
    assert_eq!(client.get_pending_admin(), None);

    client.transfer_admin(&third_admin);

    // Only the outgoing admin is authorized — accept_admin must fail because
    // it requires the pending admin's authorization.
    env.mock_auths(&[MockAuth {
        address: &new_admin,
        invoke: &MockAuthInvoke {
            contract: &contract_id,
            fn_name: "accept_admin",
            args: ().into_val(&env),
            sub_invokes: &[],
        },
    }]);
    let result = client.try_accept_admin();
    assert!(result.is_err(), "accept_admin must fail without pending admin auth");
    assert_eq!(client.get_admin(), new_admin);
    assert_eq!(client.get_pending_admin(), Some(third_admin.clone()));

    // With the pending admin's scoped auth, the transfer completes.
    env.mock_auths(&[MockAuth {
        address: &third_admin,
        invoke: &MockAuthInvoke {
            contract: &contract_id,
            fn_name: "accept_admin",
            args: ().into_val(&env),
            sub_invokes: &[],
        },
    }]);
    client.accept_admin();
    assert_eq!(client.get_admin(), third_admin);
}

// ---------------------------------------------------------------------------
// get_admin — before initialize
// ---------------------------------------------------------------------------

#[test]
fn test_get_admin_not_initialized() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);

    let result = client.try_get_admin();
    assert_eq!(result, Err(Ok(Error::NotInitialized)));
}

// ---------------------------------------------------------------------------
// create_invoice
// ---------------------------------------------------------------------------

#[test]
fn test_create_invoice_success() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    client.initialize(&admin);
    let deadline = env.ledger().timestamp() + 10_000;
    let id = client.create_invoice(&creator, &token, &1_000_000, &deadline);
    assert_eq!(id, 0);

    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.total_amount, 1_000_000);
    assert_eq!(invoice.funded_amount, 0);
    assert_eq!(invoice.status, EscrowStatus::Pending);
}

#[test]
fn test_create_invoice_invalid_amount() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    client.initialize(&admin);
    let deadline = env.ledger().timestamp() + 10_000;
    let result = client.try_create_invoice(&creator, &token, &0, &deadline);
    assert_eq!(result, Err(Ok(Error::InvalidTotalAmount)));
}

#[test]
fn test_create_invoice_deadline_boundary() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let token = Address::generate(&env);
    client.initialize(&Address::generate(&env));
    env.ledger().with_mut(|ledger| ledger.timestamp = 100);

    assert_eq!(
        client.try_create_invoice(&creator, &token, &1, &99),
        Err(Ok(Error::DeadlinePassed))
    );
    assert_eq!(client.create_invoice(&creator, &token, &1, &100), 0);
    assert_eq!(client.create_invoice(&creator, &token, &1, &101), 1);
}

// ---------------------------------------------------------------------------
// deposit
// ---------------------------------------------------------------------------

#[test]
fn test_deposit_partial_and_full_auto_release() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    // Use amounts above MIN_DEPOSIT_AMOUNT (1_000_000 stroops).
    mint(&env, &token, &token_admin, &payer, 20_000_000);

    client.initialize(&admin);
    let deadline = env.ledger().timestamp() + 10_000;
    let id = client.create_invoice(&creator, &token, &10_000_000, &deadline);

    // Partial deposit above minimum
    client.deposit(&payer, &id, &6_000_000);
    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.status, EscrowStatus::Active);
    assert_eq!(invoice.funded_amount, 6_000_000);

    // Complete deposit — triggers auto-release
    client.deposit(&payer, &id, &4_000_000);
    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.status, EscrowStatus::Released);
}

#[test]
fn test_deposit_over_funded_fails() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    mint(&env, &token, &token_admin, &payer, 20_000_000);

    client.initialize(&admin);
    let deadline = env.ledger().timestamp() + 10_000;
    let id = client.create_invoice(&creator, &token, &10_000_000, &deadline);

    let result = client.try_deposit(&payer, &id, &15_000_000);
    assert_eq!(result, Err(Ok(Error::OverFunded)));
}

#[test]
fn test_deposit_after_deadline_fails() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    mint(&env, &token, &token_admin, &payer, 20_000_000);

    client.initialize(&admin);
    // Deadline 0 — create invoice, then advance ledger past deadline before depositing.
    let id = client.create_invoice(&creator, &token, &10_000_000, &0u64);

    env.ledger().set(LedgerInfo {
        timestamp: 1,
        protocol_version: env.ledger().protocol_version(),
        sequence_number: 1,
        network_id: Default::default(),
        base_reserve: 10,
        min_temp_entry_ttl: 10,
        min_persistent_entry_ttl: 10,
        max_entry_ttl: 3_110_400,
    });

    let result = client.try_deposit(&payer, &id, &5_000_000);
    assert_eq!(result, Err(Ok(Error::DeadlinePassed)));
}

/// #45: Deposit below MIN_DEPOSIT_AMOUNT is rejected with DepositTooSmall.
#[test]
fn test_deposit_below_minimum_fails() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    mint(&env, &token, &token_admin, &payer, 10_000_000);
    client.initialize(&admin);
    let deadline = env.ledger().timestamp() + 10_000;
    let id = client.create_invoice(&creator, &token, &10_000_000, &deadline);

    // 1 stroop — classic dust-spam attack amount.
    let result = client.try_deposit(&payer, &id, &1);
    assert_eq!(result, Err(Ok(Error::DepositTooSmall)));
}

/// #45: Deposit of exactly MIN_DEPOSIT_AMOUNT (1_000_000 stroops) succeeds.
#[test]
fn test_deposit_at_minimum_succeeds() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    mint(&env, &token, &token_admin, &payer, 10_000_000);
    client.initialize(&admin);
    let deadline = env.ledger().timestamp() + 10_000;
    let id = client.create_invoice(&creator, &token, &10_000_000, &deadline);

    // Exactly MIN_DEPOSIT_AMOUNT — should succeed.
    client.deposit(&payer, &id, &1_000_000);
    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.funded_amount, 1_000_000);
}

#[test]
fn test_deposit_below_minimum_can_close_remaining_balance() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);
    let deadline = env.ledger().timestamp() + 10;
    mint(&env, &token, &token_admin, &payer, 1_000_020);
    client.initialize(&Address::generate(&env));

    for (total, first_deposit) in [(10, None), (1_000_010, Some(1_000_000))] {
        let id = client.create_invoice(&creator, &token, &total, &deadline);
        if let Some(amount) = first_deposit {
            client.deposit(&payer, &id, &amount);
        }
        let before = client.get_invoice(&id);
        assert_eq!(total - before.funded_amount, 10);
        assert_eq!(
            client.try_deposit(&payer, &id, &9),
            Err(Ok(Error::DepositTooSmall))
        );
        assert_eq!(client.get_invoice(&id).funded_amount, before.funded_amount);
        client.deposit(&payer, &id, &10);
        assert_eq!(client.get_invoice(&id).status, EscrowStatus::Released);
    }

    assert_eq!(token::Client::new(&env, &token).balance(&creator), 1_000_020);
}

// ---------------------------------------------------------------------------
// refund
// ---------------------------------------------------------------------------

#[test]
fn test_refund_after_deadline() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    mint(&env, &token, &token_admin, &payer, 20_000_000);

    client.initialize(&admin);
    // Deadline 1 second in the future
    let id = client.create_invoice(&creator, &token, &10_000_000, &1u64);

    // Deposit partial (above minimum)
    client.deposit(&payer, &id, &5_000_000);

    // Advance ledger time past deadline
    env.ledger().set(LedgerInfo {
        timestamp: 1_000_000,
        protocol_version: env.ledger().protocol_version(),
        sequence_number: 100,
        network_id: Default::default(),
        base_reserve: 10,
        min_temp_entry_ttl: 10,
        min_persistent_entry_ttl: 10,
        max_entry_ttl: 3_110_400,
    });

    let mut payers = soroban_sdk::Vec::new(&env);
    payers.push_back(payer.clone());
    client.refund(&id, &payers);

    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.status, EscrowStatus::Refunded);

    // Payer should get funds back
    let token_client = token::Client::new(&env, &token);
    assert_eq!(token_client.balance(&payer), 20_000_000);
}

#[test]
fn test_refund_in_batches() {
    assert_refund_batches(false);
}

#[test]
fn test_refund_outstanding_deposit_on_legacy_refunded_invoice() {
    assert_refund_batches(true);
}

fn assert_refund_batches(legacy_refunded: bool) {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);
    let token = create_token(&env, &admin);
    let deposit = 5_000_000;
    mint(&env, &token, &admin, &payer1, deposit);
    mint(&env, &token, &admin, &payer2, deposit);
    client.initialize(&admin);
    let id = client.create_invoice(&creator, &token, &(3 * deposit), &1);
    client.deposit(&payer1, &id, &deposit);
    client.deposit(&payer2, &id, &deposit);
    env.ledger().set_timestamp(2);

    let batch1 = soroban_sdk::vec![&env, payer1.clone()];
    let batch2 = soroban_sdk::vec![&env, payer2.clone()];
    let balances = token::Client::new(&env, &token);
    client.refund(&id, &batch1);
    assert_eq!(client.get_invoice(&id).status, EscrowStatus::Active);
    assert_eq!(client.get_invoice(&id).funded_amount, deposit);
    assert_eq!(client.get_deposit(&id, &payer1), 0);
    assert_eq!(client.get_deposit(&id, &payer2), deposit);
    assert_eq!(balances.balance(&payer1), deposit);

    if legacy_refunded {
        env.as_contract(&contract_id, || {
            let mut invoice = super::get_invoice(&env, id).unwrap();
            invoice.status = EscrowStatus::Refunded;
            invoice.funded_amount = 2 * deposit;
            super::save_invoice(&env, id, &invoice);
        });
    }

    client.refund(&id, &batch2);
    assert_eq!(client.get_invoice(&id).status, EscrowStatus::Refunded);
    assert_eq!(client.get_deposit(&id, &payer2), 0);
    assert_eq!(balances.balance(&payer2), deposit);
    assert_eq!(balances.balance(&contract_id), 0);
    assert_eq!(client.try_refund(&id, &batch2), Err(Ok(Error::InvalidStatus)));
}

/// #225: A batch of exactly `MAX_REFUND_BATCH` payers is accepted.
#[test]
fn test_refund_at_max_batch_succeeds() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let token = create_token(&env, &admin);
    let deposit = 1_000_000;
    let count = super::MAX_REFUND_BATCH;
    let total = deposit * (count as i128);

    client.initialize(&admin);
    let id = client.create_invoice(&creator, &token, &total, &1);

    let mut payers = soroban_sdk::Vec::new(&env);
    for _ in 0..count {
        let payer = Address::generate(&env);
        mint(&env, &token, &admin, &payer, deposit);
        client.deposit(&payer, &id, &deposit);
        payers.push_back(payer);
    }
    assert_eq!(client.get_invoice(&id).funded_amount, total);

    env.ledger().set_timestamp(2);
    client.refund(&id, &payers);

    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.status, EscrowStatus::Refunded);
    assert_eq!(invoice.funded_amount, 0);
    assert_eq!(token::Client::new(&env, &token).balance(&contract_id), 0);
}

/// #225: An oversized batch is rejected before any transfer or storage work.
#[test]
fn test_refund_over_max_batch_rejected_without_mutation() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let token = create_token(&env, &admin);
    let deposit = 1_000_000;
    let count = super::MAX_REFUND_BATCH + 1;
    let total = deposit * (count as i128);

    client.initialize(&admin);
    let id = client.create_invoice(&creator, &token, &total, &1);

    let mut payers = soroban_sdk::Vec::new(&env);
    let mut first_payer = None;
    for _ in 0..count {
        let payer = Address::generate(&env);
        mint(&env, &token, &admin, &payer, deposit);
        client.deposit(&payer, &id, &deposit);
        if first_payer.is_none() {
            first_payer = Some(payer.clone());
        }
        payers.push_back(payer);
    }

    env.ledger().set_timestamp(2);
    assert_eq!(
        client.try_refund(&id, &payers),
        Err(Ok(Error::RefundBatchTooLarge))
    );

    // Nothing moved and no deposit record was cleared.
    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.status, EscrowStatus::Active);
    assert_eq!(invoice.funded_amount, total);
    assert_eq!(
        token::Client::new(&env, &token).balance(&contract_id),
        total
    );
    let first_payer = first_payer.unwrap();
    assert_eq!(client.get_deposit(&id, &first_payer), deposit);
    assert_eq!(
        token::Client::new(&env, &token).balance(&first_payer),
        0
    );
}

/// #225: Consecutive capped batches each succeed; the invoice is only
/// `Refunded` once every deposit has been returned.
#[test]
fn test_refund_consecutive_capped_batches() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let token = create_token(&env, &admin);
    let deposit = 1_000_000;
    let count = super::MAX_REFUND_BATCH;
    let total = deposit * (2 * count as i128);

    client.initialize(&admin);
    let id = client.create_invoice(&creator, &token, &total, &1);

    let mut batch1 = soroban_sdk::Vec::new(&env);
    let mut batch2 = soroban_sdk::Vec::new(&env);
    for i in 0..(2 * count) {
        let payer = Address::generate(&env);
        mint(&env, &token, &admin, &payer, deposit);
        client.deposit(&payer, &id, &deposit);
        if i < count {
            batch1.push_back(payer);
        } else {
            batch2.push_back(payer);
        }
    }

    env.ledger().set_timestamp(2);
    client.refund(&id, &batch1);
    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.status, EscrowStatus::Active);
    assert_eq!(invoice.funded_amount, total - deposit * (count as i128));

    client.refund(&id, &batch2);
    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.status, EscrowStatus::Refunded);
    assert_eq!(invoice.funded_amount, 0);
    assert_eq!(token::Client::new(&env, &token).balance(&contract_id), 0);
}

/// #226: At the exact deadline a deposit is still allowed but a refund is not.
#[test]
fn test_deposit_and_refund_at_exact_deadline() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token = create_token(&env, &admin);
    let deposit = 5_000_000;

    mint(&env, &token, &admin, &payer, 2 * deposit);
    client.initialize(&admin);
    let deadline = 1_000u64;
    let id = client.create_invoice(&creator, &token, &(2 * deposit), &deadline);

    env.ledger().set_timestamp(deadline);

    // Deposit at the exact deadline is still valid.
    client.deposit(&payer, &id, &deposit);
    assert_eq!(client.get_invoice(&id).funded_amount, deposit);

    // Refund at the exact deadline is rejected.
    let payers = soroban_sdk::vec![&env, payer.clone()];
    assert_eq!(
        client.try_refund(&id, &payers),
        Err(Ok(Error::DeadlineNotPassed))
    );

    // One tick later the refund becomes available.
    env.ledger().set_timestamp(deadline + 1);
    client.refund(&id, &payers);
    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.status, EscrowStatus::Refunded);
    assert_eq!(invoice.funded_amount, 0);
    assert_eq!(token::Client::new(&env, &token).balance(&payer), 2 * deposit);
}

/// #227: `get_deposit` reports contributions while active, retains them after
/// release, and returns zero once refunded.
#[test]
fn test_get_deposit_lifecycle() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let token = create_token(&env, &admin);
    let deposit = 5_000_000;

    client.initialize(&admin);

    // Active: contributions are reported.
    let payer_active = Address::generate(&env);
    mint(&env, &token, &admin, &payer_active, deposit);
    let active_id = client.create_invoice(&creator, &token, &(2 * deposit), &10_000);
    client.deposit(&payer_active, &active_id, &deposit);
    assert_eq!(client.get_deposit(&active_id, &payer_active), deposit);

    // Released: contributions are retained as history.
    let payer_released = Address::generate(&env);
    mint(&env, &token, &admin, &payer_released, deposit);
    let released_id = client.create_invoice(&creator, &token, &deposit, &10_000);
    client.deposit(&payer_released, &released_id, &deposit);
    assert_eq!(client.get_invoice(&released_id).status, EscrowStatus::Released);
    assert_eq!(
        client.get_deposit(&released_id, &payer_released),
        deposit
    );

    // Refunded: the payer key is removed.
    let payer_refunded = Address::generate(&env);
    mint(&env, &token, &admin, &payer_refunded, deposit);
    let refunded_id = client.create_invoice(&creator, &token, &(2 * deposit), &1);
    client.deposit(&payer_refunded, &refunded_id, &deposit);
    env.ledger().set_timestamp(2);
    let payers = soroban_sdk::vec![&env, payer_refunded.clone()];
    client.refund(&refunded_id, &payers);
    assert_eq!(client.get_invoice(&refunded_id).status, EscrowStatus::Refunded);
    assert_eq!(client.get_deposit(&refunded_id, &payer_refunded), 0);
}

#[test]
fn test_refund_before_deadline_fails() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    mint(&env, &token, &token_admin, &payer, 20_000_000);

    client.initialize(&admin);
    let deadline = env.ledger().timestamp() + 100_000;
    let id = client.create_invoice(&creator, &token, &10_000_000, &deadline);
    client.deposit(&payer, &id, &5_000_000);

    let mut payers = soroban_sdk::Vec::new(&env);
    payers.push_back(payer);
    let result = client.try_refund(&id, &payers);
    assert_eq!(result, Err(Ok(Error::DeadlineNotPassed)));
}

// ---------------------------------------------------------------------------
// cancel_invoice
// ---------------------------------------------------------------------------

#[test]
fn test_cancel_invoice_by_admin() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    client.initialize(&admin);
    let deadline = env.ledger().timestamp() + 10_000;
    let id = client.create_invoice(&creator, &token, &1_000_000, &deadline);

    client.cancel_invoice(&id);
    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.status, EscrowStatus::Cancelled);
}

// ---------------------------------------------------------------------------
// Payer blacklist tests
// ---------------------------------------------------------------------------

use soroban_sdk::BytesN;

fn bytesn32(env: &Env, data: &[u8; 32]) -> BytesN<32> {
    BytesN::from_array(env, data)
}

#[test]
fn test_blacklist_payer_success() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);

    let reason = bytesn32(&env, &[1u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);

    let entry = client
        .get_blacklist_entry(&payer)
        .expect("blacklist entry not found");
    assert!(!entry.finalised);
    assert!(entry.appeal_hash.is_none());
}

#[test]
fn test_blacklist_blocks_finalised_payer_deposit() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    mint(&env, &token, &token_admin, &payer, 20_000_000);
    client.initialize(&admin);

    // Blacklist and finalise with uphold.
    let reason = bytesn32(&env, &[1u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);
    client.finalise_blacklist(&admin, &payer, &true);

    // Create invoice and try to deposit — must fail with PayerBlacklisted.
    let deadline = env.ledger().timestamp() + 10_000;
    let id = client.create_invoice(&creator, &token, &10_000_000, &deadline);
    let result = client.try_deposit(&payer, &id, &5_000_000);
    assert_eq!(result, Err(Ok(Error::PayerBlacklisted)));
}

#[test]
fn test_blacklist_blocks_finalised_payer_pay_invoice() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    mint(&env, &token, &token_admin, &payer, 20_000_000);
    client.initialize(&admin);

    // Blacklist and finalise with uphold.
    let reason = bytesn32(&env, &[1u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);
    client.finalise_blacklist(&admin, &payer, &true);

    let deadline = env.ledger().timestamp() + 10_000;
    let id = client.create_invoice(&creator, &token, &10_000_000, &deadline);
    let result = client.try_pay_invoice(&payer, &id, &5_000_000);
    assert_eq!(result, Err(Ok(Error::PayerBlacklisted)));
}

#[test]
fn test_appeal_then_reinstate_allows_deposit() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    mint(&env, &token, &token_admin, &payer, 20_000_000);
    client.initialize(&admin);

    // Blacklist the payer.
    let reason = bytesn32(&env, &[2u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);

    // Payer submits appeal (within appeal window, ledger not advanced).
    let appeal = bytesn32(&env, &[3u8; 32]);
    client.submit_appeal(&payer, &0u64, &appeal);

    let entry = client
        .get_blacklist_entry(&payer)
        .expect("entry must exist");
    assert!(entry.appeal_hash.is_some());

    // Admin reinstates (uphold: false).
    client.finalise_blacklist(&admin, &payer, &false);

    // Payer should now be able to deposit above minimum.
    let deadline = env.ledger().timestamp() + 10_000;
    let id = client.create_invoice(&creator, &token, &10_000_000, &deadline);
    client.deposit(&payer, &id, &5_000_000);

    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.funded_amount, 5_000_000);
}

#[test]
fn test_finalise_uphold_keeps_ban() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);

    let reason = bytesn32(&env, &[4u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);
    client.finalise_blacklist(&admin, &payer, &true);

    let entry = client
        .get_blacklist_entry(&payer)
        .expect("entry must exist");
    assert!(entry.finalised);
    assert!(entry.upheld);
    assert!(client.is_payer_blacklisted(&payer));
}

#[test]
fn test_non_admin_cannot_blacklist() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let attacker = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);

    let reason = bytesn32(&env, &[5u8; 32]);
    // Attacker tries to blacklist — stored admin is the real admin,
    // but attacker.require_auth() will be called so it will work in
    // mock environment, but the address check fails. Wait — in mock,
    // mock_all_auths bypasses require_auth. But we check admin != stored_admin.
    let result = client.try_blacklist_payer(&attacker, &payer, &reason);
    assert_eq!(result, Err(Ok(Error::NotAdmin)));
}

#[test]
fn test_blacklist_entry_emits_event() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);

    let reason = bytesn32(&env, &[6u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);

    let events = env.events().all();
    let found = events.events().iter().any(|event| {
        if let Some(topics) = xdr_event_topics(&env, event) {
            topics == (symbol_short!("blacklist"), symbol_short!("bl_add")).into_val(&env)
        } else {
            false
        }
    });
    assert!(found, "bl_add event not emitted");
}

#[test]
fn test_finalise_blacklist_emits_event() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);

    let reason = bytesn32(&env, &[7u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);
    client.finalise_blacklist(&admin, &payer, &true);

    let events = env.events().all();
    let found = events.events().iter().any(|event| {
        if let Some(topics) = xdr_event_topics(&env, event) {
            topics == (symbol_short!("blacklist"), symbol_short!("bl_fin")).into_val(&env)
        } else {
            false
        }
    });
    assert!(found, "bl_fin event not emitted");
}

#[test]
fn test_is_payer_blacklisted_returns_false_for_non_blacklisted() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);
    assert!(!client.is_payer_blacklisted(&payer));
}

#[test]
fn test_cannot_finalise_twice() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);

    let reason = bytesn32(&env, &[8u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);
    client.finalise_blacklist(&admin, &payer, &true);

    let result = client.try_finalise_blacklist(&admin, &payer, &true);
    assert_eq!(result, Err(Ok(Error::AlreadyFinalised)));
}

// ---------------------------------------------------------------------------
// #735: get_escrow_balance
// ---------------------------------------------------------------------------

#[test]
fn test_get_escrow_balance_existing_invoice_returns_funded_amount() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);

    let token = create_token(&env, &token_admin);
    // Use amounts above MIN_DEPOSIT_AMOUNT (1_000_000 stroops).
    let total: i128 = 10_000_000;
    let deposit_amount: i128 = 4_000_000;
    let deadline: u64 = env.ledger().timestamp() + 10_000;

    // Mint enough tokens to the payer.
    mint(&env, &token, &token_admin, &payer, total);

    let invoice_id = client.create_invoice(&Address::generate(&env), &token, &total, &deadline);

    // Before any deposit, balance should equal 0.
    assert_eq!(client.get_escrow_balance(&invoice_id), 0);

    // Deposit a partial amount.
    client.deposit(&payer, &invoice_id, &deposit_amount);

    // Balance must reflect the deposited amount.
    assert_eq!(client.get_escrow_balance(&invoice_id), deposit_amount);
}

#[test]
fn test_get_escrow_balance_unknown_invoice_returns_zero() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin);

    // Invoice ID 9999 was never created — must return 0, not panic.
    assert_eq!(client.get_escrow_balance(&9999), 0);
}

// ---------------------------------------------------------------------------
// #736: EscrowReleased event
// ---------------------------------------------------------------------------

#[test]
fn test_release_emits_escrow_released_event() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);

    let token = create_token(&env, &token_admin);
    // Use an amount above MIN_DEPOSIT_AMOUNT (1_000_000 stroops).
    let total: i128 = 5_000_000;
    let deadline: u64 = env.ledger().timestamp() + 10_000;

    mint(&env, &token, &token_admin, &payer, total);

    let invoice_id = client.create_invoice(&creator, &token, &total, &deadline);

    // Deposit the full amount so the invoice becomes fully funded.
    client.deposit(&payer, &invoice_id, &total);

    // Verify EscrowReleased event was emitted.
    let all_events = env.events().all();
    let mut found = false;
    for event in all_events.events().iter() {
        // Topics for the structured release event are (escrow, released).
        if let Some(topics) = xdr_event_topics(&env, event) {
            if topics.len() >= 2 {
                if let Ok(t0) = <soroban_sdk::Symbol as soroban_sdk::TryFromVal<
                    Env,
                    soroban_sdk::Val,
                >>::try_from_val(&env, &topics.get_unchecked(0))
                {
                    if let Ok(t1) = <soroban_sdk::Symbol as soroban_sdk::TryFromVal<
                        Env,
                        soroban_sdk::Val,
                    >>::try_from_val(
                        &env, &topics.get_unchecked(1)
                    ) {
                        if t0 == symbol_short!("escrow") && t1 == symbol_short!("released") {
                            found = true;
                            break;
                        }
                    }
                }
            }
        }

        let events = env.events().all().filter_by_contract(&contract_id);
        let legacy_topics: soroban_sdk::Vec<Val> =
            (symbol_short!("escrow"), symbol_short!("released"), invoice_id).into_val(&env);
        let structured_topics: soroban_sdk::Vec<Val> =
            (symbol_short!("escrow"), symbol_short!("released")).into_val(&env);
        let mut releases = events.events().iter().filter_map(|event| {
            let topics = xdr_event_topics(&env, event)?;
            let soroban_sdk::xdr::ContractEventBody::V0(body) = &event.body;
            let data = Val::try_from_val(&env, &body.data).ok()?;
            (topics == legacy_topics || topics == structured_topics).then_some((topics, data))
        });

        let (topics, data) = releases.next().expect("legacy release event");
        assert_eq!(topics, legacy_topics);
        assert_eq!(i128::try_from_val(&env, &data).unwrap(), total);

        let (topics, data) = releases.next().expect("structured release event");
        assert_eq!(topics, structured_topics);
        let event = EscrowReleased::try_from_val(&env, &data).unwrap();
        assert_eq!(event.invoice_id, invoice_id);
        assert_eq!(event.recipient, creator);
        assert_eq!(event.amount, total);
        assert!(releases.next().is_none());
    }
}

// ---------------------------------------------------------------------------
// #43: Reentrancy guard tests
// ---------------------------------------------------------------------------

/// #43: Calling deposit while the lock is held fails with Reentrancy error.
/// We simulate this by setting the lock manually before the call.
#[test]
fn test_deposit_reentrancy_guard_blocks_when_locked() {
    use soroban_sdk::symbol_short;
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    mint(&env, &token, &token_admin, &payer, 20_000_000);
    client.initialize(&admin);
    let deadline = env.ledger().timestamp() + 10_000;
    let _id = client.create_invoice(&creator, &token, &10_000_000, &deadline);

    // Manually set the reentrancy lock in instance storage to simulate a
    // mid-execution lock that was not released (simulates reentrancy).
    env.as_contract(&contract_id, || {
        env.storage().instance().set(&symbol_short!("lock"), &true);
    });

    let result = client.try_deposit(&payer, &_id, &5_000_000);
    assert_eq!(result, Err(Ok(Error::Reentrancy)));
}

/// #43: After a normal deposit completes, the lock is released and further deposits succeed.
#[test]
fn test_deposit_reentrancy_lock_released_after_call() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    mint(&env, &token, &token_admin, &payer, 20_000_000);
    client.initialize(&admin);
    let deadline = env.ledger().timestamp() + 10_000;
    let id = client.create_invoice(&creator, &token, &10_000_000, &deadline);

    // First deposit succeeds and releases the lock.
    client.deposit(&payer, &id, &5_000_000);
    // Second deposit also succeeds (lock was properly released).
    client.deposit(&payer, &id, &5_000_000);

    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.status, EscrowStatus::Released);
}

// ---------------------------------------------------------------------------
// #44: Appeal window uses ledger sequence tests
// ---------------------------------------------------------------------------

/// #44: Appeal submitted within the ledger window succeeds.
#[test]
fn test_appeal_within_ledger_window_succeeds() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);

    let reason = bytesn32(&env, &[10u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);

    // Verify ban_ledger is stored correctly.
    let entry = client
        .get_blacklist_entry(&payer)
        .expect("entry must exist");
    assert_eq!(entry.ban_ledger, env.ledger().sequence());

    // Advance ledger by less than APPEAL_WINDOW_LEDGERS (360).
    let ban_seq = env.ledger().sequence();
    env.ledger().set(LedgerInfo {
        timestamp: env.ledger().timestamp() + 100,
        protocol_version: env.ledger().protocol_version(),
        sequence_number: ban_seq + 100,
        network_id: Default::default(),
        base_reserve: 10,
        min_temp_entry_ttl: 10,
        min_persistent_entry_ttl: 10,
        max_entry_ttl: 3_110_400,
    });

    // Appeal within window — should succeed.
    let appeal = bytesn32(&env, &[11u8; 32]);
    client.submit_appeal(&payer, &0u64, &appeal);

    let entry = client
        .get_blacklist_entry(&payer)
        .expect("entry must exist");
    assert!(entry.appeal_hash.is_some());
}

/// #44: Appeal submitted after APPEAL_WINDOW_LEDGERS ledgers fails with AppealWindowExpired.
#[test]
fn test_appeal_after_ledger_window_fails() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);

    let reason = bytesn32(&env, &[12u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);

    let ban_seq = env.ledger().sequence();
    // Advance ledger past APPEAL_WINDOW_LEDGERS (360 ledgers).
    env.ledger().set(LedgerInfo {
        timestamp: env.ledger().timestamp() + 10_000,
        protocol_version: env.ledger().protocol_version(),
        sequence_number: ban_seq + 361,
        network_id: Default::default(),
        base_reserve: 10,
        min_temp_entry_ttl: 10,
        min_persistent_entry_ttl: 10,
        max_entry_ttl: 3_110_400,
    });

    let appeal = bytesn32(&env, &[13u8; 32]);
    let result = client.try_submit_appeal(&payer, &0u64, &appeal);
    assert_eq!(result, Err(Ok(Error::AppealWindowExpired)));
}

// ---------------------------------------------------------------------------
// #230: get_appeal_deadline exposes the effective cutoff in ledger units
// ---------------------------------------------------------------------------

/// #230: The reported deadline equals ban_ledger + APPEAL_WINDOW_LEDGERS, the
/// appeal is accepted at exactly that ledger, and rejected one ledger later.
#[test]
fn test_appeal_deadline_matches_accepted_endpoint() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);

    let reason = bytesn32(&env, &[20u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);

    let ban_seq = env.ledger().sequence();
    let deadline = client.get_appeal_deadline(&payer);
    assert_eq!(deadline, ban_seq + 360);

    // Advance to exactly the reported deadline — appeal must be accepted.
    env.ledger().set(LedgerInfo {
        timestamp: env.ledger().timestamp() + 100,
        protocol_version: env.ledger().protocol_version(),
        sequence_number: deadline,
        network_id: Default::default(),
        base_reserve: 10,
        min_temp_entry_ttl: 10,
        min_persistent_entry_ttl: 10,
        max_entry_ttl: 3_110_400,
    });

    let appeal = bytesn32(&env, &[21u8; 32]);
    client.submit_appeal(&payer, &0u64, &appeal);
    let entry = client.get_blacklist_entry(&payer).expect("entry must exist");
    assert!(entry.appeal_hash.is_some());
}

/// #230: One ledger past the reported deadline the appeal is rejected.
#[test]
fn test_appeal_deadline_plus_one_rejected() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);

    let reason = bytesn32(&env, &[22u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);

    let deadline = client.get_appeal_deadline(&payer);

    env.ledger().set(LedgerInfo {
        timestamp: env.ledger().timestamp() + 100,
        protocol_version: env.ledger().protocol_version(),
        sequence_number: deadline + 1,
        network_id: Default::default(),
        base_reserve: 10,
        min_temp_entry_ttl: 10,
        min_persistent_entry_ttl: 10,
        max_entry_ttl: 3_110_400,
    });

    let appeal = bytesn32(&env, &[23u8; 32]);
    let result = client.try_submit_appeal(&payer, &0u64, &appeal);
    assert_eq!(result, Err(Ok(Error::AppealWindowExpired)));
}

// ---------------------------------------------------------------------------
// #232: Creation event carries the escrow token
// ---------------------------------------------------------------------------

/// #232: Two invoices created with different assets are distinguishable from
/// their creation events alone.
#[test]
fn test_create_invoice_event_includes_token() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token_a = create_token(&env, &token_admin);
    let token_b = create_token(&env, &token_admin);

    client.initialize(&admin);
    let deadline = env.ledger().timestamp() + 10_000;
    client.create_invoice(&creator, &token_a, &1_000_000, &deadline);
    client.create_invoice(&creator, &token_b, &1_000_000, &deadline);

    let events = env.events().all();
    let mut seen_a = false;
    let mut seen_b = false;
    for event in events.events().iter() {
        if let Some(topics) = xdr_event_topics(&env, event) {
            if topics.len() >= 3 {
                if let Ok(t0) = <soroban_sdk::Symbol as soroban_sdk::TryFromVal<Env, soroban_sdk::Val>>::try_from_val(
                    &env,
                    &topics.get_unchecked(0),
                ) {
                    if let Ok(t1) = <soroban_sdk::Symbol as soroban_sdk::TryFromVal<Env, soroban_sdk::Val>>::try_from_val(
                        &env,
                        &topics.get_unchecked(1),
                    ) {
                        if t0 == symbol_short!("escrow") && t1 == symbol_short!("created") {
                            if let Ok(token_val) = <Address as soroban_sdk::TryFromVal<Env, soroban_sdk::Val>>::try_from_val(
                                &env,
                                &topics.get_unchecked(2),
                            ) {
                                if token_val == token_a {
                                    seen_a = true;
                                }
                                if token_val == token_b {
                                    seen_b = true;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(seen_a, "creation event for token A not distinguishable");
    assert!(seen_b, "creation event for token B not distinguishable");
}

// ---------------------------------------------------------------------------
// #233: Recovery policy for upheld blacklist entries
// ---------------------------------------------------------------------------

/// #233: Retiring an upheld entry restores eligibility while preserving the
/// historical upheld outcome.
#[test]
fn test_retire_upheld_blacklist_restores_eligibility() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = create_token(&env, &token_admin);

    mint(&env, &token, &token_admin, &payer, 20_000_000);
    client.initialize(&admin);

    let reason = bytesn32(&env, &[30u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);
    client.finalise_blacklist(&admin, &payer, &true);
    assert!(client.is_payer_blacklisted(&payer));

    client.retire_blacklist(&admin, &payer);

    // Eligibility restored.
    assert!(!client.is_payer_blacklisted(&payer));

    // Historical outcome retained.
    let entry = client.get_blacklist_entry(&payer).expect("entry must exist");
    assert!(entry.finalised);
    assert!(entry.upheld);

    // Deposit and pay_invoice succeed again.
    let deadline = env.ledger().timestamp() + 10_000;
    let id = client.create_invoice(&creator, &token, &10_000_000, &deadline);
    client.deposit(&payer, &id, &5_000_000);
    client.pay_invoice(&payer, &id, &5_000_000);

    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.status, EscrowStatus::Released);
}

/// #233: Retiring an entry that was not upheld returns the typed error.
#[test]
fn test_retire_non_upheld_blacklist_fails() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let payer = Address::generate(&env);

    client.initialize(&admin);

    let reason = bytesn32(&env, &[31u8; 32]);
    client.blacklist_payer(&admin, &payer, &reason);

    // Not finalised yet — cannot retire.
    let result = client.try_retire_blacklist(&admin, &payer);
    assert_eq!(result, Err(Ok(Error::NotUpheld)));
}

// ---------------------------------------------------------------------------
// #231: cancel_invoice authorization / error surface
// ---------------------------------------------------------------------------

/// #231: cancel_invoice on an uninitialized contract returns NotInitialized.
#[test]
fn test_cancel_invoice_not_initialized() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);

    let result = client.try_cancel_invoice(&0u64);
    assert_eq!(result, Err(Ok(Error::NotInitialized)));
}

/// #231: cancel_invoice on an unknown invoice returns InvoiceNotFound.
#[test]
fn test_cancel_invoice_unknown_invoice() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin);

    let result = client.try_cancel_invoice(&9999u64);
    assert_eq!(result, Err(Ok(Error::InvoiceNotFound)));
}

/// Deposit exceeding the remaining amount returns OverFunded.
#[test]
fn test_deposit_over_funded() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer = Address::generate(&env);

    let token = create_token(&env, &admin);
    mint(&env, &token, &admin, &payer, 5_000_000);

    client.initialize(&admin);
    let id = client.create_invoice(&creator, &token, &10_000_000, &10_000);
    client.deposit(&payer, &id, &1_000_000);

    assert_eq!(
        client.try_deposit(&payer, &id, &i128::MAX),
        Err(Ok(Error::OverFunded))
    );
    let invoice = client.get_invoice(&id);
    assert_eq!(invoice.funded_amount, 1_000_000);
    assert_eq!(invoice.status, EscrowStatus::Active);
    assert_eq!(client.get_deposit(&id, &payer), 1_000_000);
    let balances = token::Client::new(&env, &token);
    assert_eq!(balances.balance(&payer), 4_000_000);
    assert_eq!(balances.balance(&contract_id), 1_000_000);
    assert_eq!(balances.balance(&creator), 0);
}

// ---------------------------------------------------------------------------
// #421: invalid create_invoice preserves next invoice ID and emits no event
// ---------------------------------------------------------------------------

#[test]
fn test_invalid_create_invoice_preserves_next_id_and_emits_no_event() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let token = create_token(&env, &admin);

    client.initialize(&admin);
    env.ledger().set_timestamp(1_000);

    let id0 = client.create_invoice(&creator, &token, &1_000_000, &2_000);
    assert_eq!(id0, 0);
    assert_eq!(env.events().all().events().len(), 1);

    // Zero amount
    assert_eq!(
        client.try_create_invoice(&creator, &token, &0, &2_000),
        Err(Ok(Error::InvalidTotalAmount))
    );
    assert_eq!(env.events().all().events().len(), 0);
    assert!(matches!(
        client.try_get_invoice(&1),
        Err(Ok(Error::InvoiceNotFound))
    ));

    // Negative amount
    assert_eq!(
        client.try_create_invoice(&creator, &token, &-500, &2_000),
        Err(Ok(Error::InvalidTotalAmount))
    );
    assert_eq!(env.events().all().events().len(), 0);
    assert!(matches!(
        client.try_get_invoice(&1),
        Err(Ok(Error::InvoiceNotFound))
    ));

    // Past deadline
    assert_eq!(
        client.try_create_invoice(&creator, &token, &1_000_000, &999),
        Err(Ok(Error::DeadlinePassed))
    );
    assert_eq!(env.events().all().events().len(), 0);
    assert!(matches!(
        client.try_get_invoice(&1),
        Err(Ok(Error::InvoiceNotFound))
    ));

    // Next valid invoice gets the consecutive ID 1 and emits its creation event.
    let id1 = client.create_invoice(&creator, &token, &2_000_000, &3_000);
    assert_eq!(id1, id0 + 1);
    let events = env.events().all();
    assert_eq!(events.events().len(), 1);
    let topics = xdr_event_topics(&env, events.events().first().unwrap()).unwrap();
    let topic_id: u64 =
        <u64 as soroban_sdk::TryFromVal<Env, Val>>::try_from_val(&env, &topics.get_unchecked(2))
            .unwrap();
    assert_eq!(topic_id, id1);
}

// ---------------------------------------------------------------------------
// #422: reject escrow refund batches that exceed invoice liability
// ---------------------------------------------------------------------------

#[test]
fn test_refund_rejects_inconsistent_liability_and_rolls_back() {
    let (env, contract_id) = setup();
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let creator = Address::generate(&env);
    let payer1 = Address::generate(&env);
    let payer2 = Address::generate(&env);
    let token = create_token(&env, &admin);
    let deposit = 5_000_000;
    mint(&env, &token, &admin, &payer1, deposit);
    mint(&env, &token, &admin, &payer2, deposit);

    client.initialize(&admin);
    let id = client.create_invoice(&creator, &token, &(3 * deposit), &100);
    client.deposit(&payer1, &id, &deposit);
    client.deposit(&payer2, &id, &deposit);
    env.ledger().set_timestamp(200);

    // Legacy-state fixture: funded_amount is smaller than recorded deposits.
    env.as_contract(&contract_id, || {
        let mut invoice = super::get_invoice(&env, id).unwrap();
        invoice.funded_amount = deposit + 2_000_000; // 7_000_000 < 10_000_000
        super::save_invoice(&env, id, &invoice);
    });

    let batch = soroban_sdk::vec![&env, payer1.clone(), payer2.clone()];
    assert_eq!(
        client.try_refund(&id, &batch),
        Err(Ok(Error::RefundExceedsLiability))
    );

    // Verify full rollback: no transfers, no deposit removals, no events, no state mutation.
    let balances = token::Client::new(&env, &token);
    assert_eq!(env.events().all().events().len(), 0);
    assert_eq!(client.get_invoice(&id).funded_amount, deposit + 2_000_000);
    assert_eq!(client.get_invoice(&id).status, EscrowStatus::Active);
    assert_eq!(client.get_deposit(&id, &payer1), deposit);
    assert_eq!(client.get_deposit(&id, &payer2), deposit);
    assert_eq!(balances.balance(&contract_id), 2 * deposit);
    assert_eq!(balances.balance(&payer1), 0);
    assert_eq!(balances.balance(&payer2), 0);

    // Negative funded_amount in legacy state is also rejected.
    env.as_contract(&contract_id, || {
        let mut invoice = super::get_invoice(&env, id).unwrap();
        invoice.funded_amount = -1;
        super::save_invoice(&env, id, &invoice);
    });
    assert_eq!(
        client.try_refund(&id, &batch),
        Err(Ok(Error::RefundExceedsLiability))
    );

    // Restore consistent funded_amount and verify it reaches exactly zero.
    env.as_contract(&contract_id, || {
        let mut invoice = super::get_invoice(&env, id).unwrap();
        invoice.funded_amount = 2 * deposit;
        super::save_invoice(&env, id, &invoice);
    });
    client.refund(&id, &batch);
    let final_invoice = client.get_invoice(&id);
    assert_eq!(final_invoice.funded_amount, 0);
    assert_eq!(final_invoice.status, EscrowStatus::Refunded);
    assert_eq!(balances.balance(&contract_id), 0);
    assert_eq!(balances.balance(&payer1), deposit);
    assert_eq!(balances.balance(&payer2), deposit);
}
