#![cfg(test)]
#![allow(clippy::all)]

use super::*;
use soroban_sdk::{testutils::Address as _, Address, Env};

fn setup() -> (Env, Address, Address) {
    let env = Env::default();
    env.mock_all_auths();

    let split_id = Address::generate(&env);
    let admin = Address::generate(&env);
    let dashboard_id = env.register(DashboardContract, ());

    let client = DashboardContractClient::new(&env, &dashboard_id);
    client.initialize(&admin, &split_id);

    (env, split_id, dashboard_id)
}

#[test]
fn test_initial_dashboard_empty() {
    let (env, _, dashboard_id) = setup();
    let client = DashboardContractClient::new(&env, &dashboard_id);

    let creator = Address::generate(&env);
    let dash = client.get_creator_dashboard(&creator);

    assert_eq!(dash.invoice_count, 0);
    assert_eq!(dash.total_volume, 0);
    assert_eq!(dash.released_count, 0);
    assert_eq!(dash.refunded_count, 0);
    assert_eq!(dash.released_volume, 0);
}

#[test]
fn test_record_created_updates_stats() {
    let (env, split_id, dashboard_id) = setup();
    let client = DashboardContractClient::new(&env, &dashboard_id);

    let creator = Address::generate(&env);

    client.record_created(&split_id, &creator, &1000_i128);
    client.record_created(&split_id, &creator, &2000_i128);

    let dash = client.get_creator_dashboard(&creator);
    assert_eq!(dash.invoice_count, 2);
    assert_eq!(dash.total_volume, 3000);
    assert_eq!(dash.released_count, 0);
    assert_eq!(dash.refunded_count, 0);
    assert_eq!(dash.released_volume, 0);
}

#[test]
fn test_record_released_updates_stats() {
    let (env, split_id, dashboard_id) = setup();
    let client = DashboardContractClient::new(&env, &dashboard_id);

    let creator = Address::generate(&env);

    client.record_created(&split_id, &creator, &5000_i128);
    client.record_released(&split_id, &creator, &3000_i128);
    client.record_released(&split_id, &creator, &2000_i128);

    let dash = client.get_creator_dashboard(&creator);
    assert_eq!(dash.invoice_count, 1);
    assert_eq!(dash.total_volume, 5000);
    assert_eq!(dash.released_count, 2);
    assert_eq!(dash.refunded_count, 0);
    assert_eq!(dash.released_volume, 5000);
}

#[test]
fn test_record_refunded_updates_stats() {
    let (env, split_id, dashboard_id) = setup();
    let client = DashboardContractClient::new(&env, &dashboard_id);

    let creator = Address::generate(&env);

    client.record_created(&split_id, &creator, &1000_i128);
    client.record_refunded(&split_id, &creator, &1000_i128);

    let dash = client.get_creator_dashboard(&creator);
    assert_eq!(dash.invoice_count, 1);
    assert_eq!(dash.total_volume, 1000);
    assert_eq!(dash.released_count, 0);
    assert_eq!(dash.refunded_count, 1);
    assert_eq!(dash.released_volume, 0);
    assert_eq!(dash.refunded_volume, 1000);
}

#[test]
fn test_stats_are_per_creator() {
    let (env, split_id, dashboard_id) = setup();
    let client = DashboardContractClient::new(&env, &dashboard_id);

    let creator_a = Address::generate(&env);
    let creator_b = Address::generate(&env);

    client.record_created(&split_id, &creator_a, &100_i128);
    client.record_created(&split_id, &creator_a, &200_i128);
    client.record_created(&split_id, &creator_b, &500_i128);
    client.record_released(&split_id, &creator_a, &300_i128);
    client.record_refunded(&split_id, &creator_b, &500_i128);

    let dash_a = client.get_creator_dashboard(&creator_a);
    assert_eq!(dash_a.invoice_count, 2);
    assert_eq!(dash_a.total_volume, 300);
    assert_eq!(dash_a.released_count, 1);
    assert_eq!(dash_a.refunded_count, 0);
    assert_eq!(dash_a.released_volume, 300);

    let dash_b = client.get_creator_dashboard(&creator_b);
    assert_eq!(dash_b.invoice_count, 1);
    assert_eq!(dash_b.total_volume, 500);
    assert_eq!(dash_b.released_count, 0);
    assert_eq!(dash_b.refunded_count, 1);
    assert_eq!(dash_b.released_volume, 0);
}

#[test]
fn test_unauthorized_caller_rejected() {
    let env = Env::default();

    let split_id = Address::generate(&env);
    let admin = Address::generate(&env);
    let dashboard_id = env.register(DashboardContract, ());

    let client = DashboardContractClient::new(&env, &dashboard_id);
    client.initialize(&admin, &split_id);

    let creator = Address::generate(&env);

    // Call without mock_all_auths — require_auth() on the authorized address will fail
    // because the test caller is not the authorized split contract.
    assert!(client.try_record_created(&split_id, &creator, &100_i128).is_err());
}

// ---------------------------------------------------------------------------
// #390 — Overflow rejection is atomic for counters and volumes
// ---------------------------------------------------------------------------

#[test]
fn test_record_created_overflow_is_atomic() {
    let (env, split_id, dashboard_id) = setup();
    let client = DashboardContractClient::new(&env, &dashboard_id);

    let creator = Address::generate(&env);

    // Seed a near-boundary aggregate: total_volume at i128::MAX.
    client.record_created(&split_id, &creator, &i128::MAX);
    let before = client.get_creator_dashboard(&creator);
    assert_eq!(before.invoice_count, 1);
    assert_eq!(before.total_volume, i128::MAX);

    // Attempt one operation beyond the representable limit.
    assert!(client.try_record_created(&split_id, &creator, &1_i128).is_err());

    // Aggregate must be unchanged and no event emitted.
    let after = client.get_creator_dashboard(&creator);
    assert_eq!(after.invoice_count, before.invoice_count);
    assert_eq!(after.total_volume, before.total_volume);
    assert_eq!(after.released_count, before.released_count);
    assert_eq!(after.refunded_count, before.refunded_count);
    assert_eq!(after.released_volume, before.released_volume);
    assert_eq!(after.refunded_volume, before.refunded_volume);
    assert_eq!(env.events().all().len(), 1);
}

#[test]
fn test_record_released_overflow_is_atomic() {
    let (env, split_id, dashboard_id) = setup();
    let client = DashboardContractClient::new(&env, &dashboard_id);

    let creator = Address::generate(&env);

    // Seed a near-boundary aggregate: released_volume at i128::MAX.
    client.record_created(&split_id, &creator, &i128::MAX);
    client.record_released(&split_id, &creator, &i128::MAX);
    let before = client.get_creator_dashboard(&creator);
    assert_eq!(before.released_count, 1);
    assert_eq!(before.released_volume, i128::MAX);

    // Attempt one operation beyond the representable limit.
    assert!(client.try_record_released(&split_id, &creator, &1_i128).is_err());

    // Aggregate must be unchanged and no event emitted.
    let after = client.get_creator_dashboard(&creator);
    assert_eq!(after.invoice_count, before.invoice_count);
    assert_eq!(after.total_volume, before.total_volume);
    assert_eq!(after.released_count, before.released_count);
    assert_eq!(after.refunded_count, before.refunded_count);
    assert_eq!(after.released_volume, before.released_volume);
    assert_eq!(after.refunded_volume, before.refunded_volume);
    assert_eq!(env.events().all().len(), 2);
}

// ---------------------------------------------------------------------------
// #83 — Multi-instance split contract registry tests
// ---------------------------------------------------------------------------

#[contract]
struct DashboardReporter;

#[contractimpl]
impl DashboardReporter {
    pub fn create(env: Env, dashboard: Address, creator: Address, total: i128) {
        DashboardContractClient::new(&env, &dashboard).record_created(
            &env.current_contract_address(),
            &creator,
            &total,
        );
    }
}

#[test]
fn test_multiple_split_contracts_can_report() {
    let env = Env::default();
    let split_a = env.register(DashboardReporter, ());
    let split_b = env.register(DashboardReporter, ());
    let admin = Address::generate(&env);
    let dashboard_id = env.register(DashboardContract, ());
    let client = DashboardContractClient::new(&env, &dashboard_id);
    client.initialize(&admin, &split_a);

    let creator = Address::generate(&env);
    client.record_created(&split_a, &creator, &1000_i128);
    client.record_created(&split_b, &creator, &2000_i128);

    reporter_b.create(&dashboard_id, &creator, &2000);
    let dash = client.get_creator_dashboard(&creator);
    assert_eq!(dash.invoice_count, 2);
    assert_eq!(dash.total_volume, 3000);
}

/// Registering the same split contract twice is idempotent (#83).
#[test]
fn test_register_split_contract_idempotent() {
    let (env, split_a, dashboard_id) = setup();
    let client = DashboardContractClient::new(&env, &dashboard_id);

    client.register_split_contract(&split_a);
    assert!(client.is_authorized_split_contract(&split_a));
}

/// An unregistered split contract is not authorized (#83).
#[test]
fn test_unregistered_split_contract_not_authorized() {
    let (env, _split_a, dashboard_id) = setup();
    let client = DashboardContractClient::new(&env, &dashboard_id);

    let stranger = Address::generate(&env);
    assert!(!client.is_authorized_split_contract(&stranger));
}

// ---------------------------------------------------------------------------
// #84 — Admin rotation and authorized contract management tests
// ---------------------------------------------------------------------------

/// The admin can update the authorized contract, and the new address can report (#84).
#[test]
fn test_set_authorized_contract_as_admin() {
    let (env, _, dashboard_id) = setup();
    let client = DashboardContractClient::new(&env, &dashboard_id);

    let new_split = Address::generate(&env);
    client.set_authorized_contract(&new_split);

    assert!(client.is_authorized_split_contract(&new_split));

    let creator = Address::generate(&env);
    client.record_created(&new_split, &creator, &1000_i128);

    let dash = client.get_creator_dashboard(&creator);
    assert_eq!(dash.invoice_count, 1);
    assert_eq!(dash.total_volume, 1000);
}

/// The admin can rotate the admin address (#84).
#[test]
fn test_set_admin_rotates_admin() {
    let (env, _, dashboard_id) = setup();
    let client = DashboardContractClient::new(&env, &dashboard_id);

    let new_admin = Address::generate(&env);
    client.set_admin(&new_admin);

    // New admin can still perform administrative actions.
    let new_split = Address::generate(&env);
    client.set_authorized_contract(&new_split);
    assert!(client.is_authorized_split_contract(&new_split));
}

// ----------------------------------------
