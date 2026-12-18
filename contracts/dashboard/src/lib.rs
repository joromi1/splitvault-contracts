#![no_std]

//! Dashboard contract: aggregates per-creator invoice metrics.
//!
//! The split contract calls into this contract to record invoice lifecycle
//! events. Metrics are stored per creator so the frontend can render a
//! dashboard without scanning the full invoice history.

use soroban_sdk::{contract, contractimpl, contracttype, symbol_short, Address, Env, Symbol};

/// Lifecycle counts and raw amount sums for one creator.
/// Volume fields carry no token denomination and can include multiple assets.
#[contracttype]
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CreatorDashboard {
    pub invoice_count: u64,
    pub total_volume: i128,
    pub released_count: u64,
    pub refunded_count: u64,
    pub released_volume: i128,
    pub refunded_volume: i128,
}

const AGGREGATE_TTL_LEDGERS: u32 = 240_000;

fn refresh_aggregate_ttl(env: &Env, key: &(Symbol, Address)) {
    let target = AGGREGATE_TTL_LEDGERS.min(env.storage().max_ttl());
    env.storage()
        .persistent()
        .extend_ttl(key, target / 2, target);
}

fn require_admin(env: &Env) {
    DashboardContract::get_admin(env.clone()).require_auth();
}

fn is_authorized_split_contract(env: &Env, caller: &Address) -> bool {
    env.storage()
        .instance()
        .get(&authorized_contract_key(caller))
        .unwrap_or(false)
}

fn require_authorized_split_contract(env: &Env, caller: &Address) {
    assert!(
        is_authorized_split_contract(env, caller),
        "unauthorized split contract"
    );
    // Soroban authenticates the registered Split when it invokes the dashboard directly.
    caller.require_auth();
}

fn admin_key() -> Symbol {
    symbol_short!("admin")
}

fn authorized_contract_key(split_contract: &Address) -> (Symbol, Address) {
    (symbol_short!("auth_ctr"), split_contract.clone())
}

fn creator_dashboard_key(creator: &Address) -> (Symbol, Address) {
    (symbol_short!("cr_dash"), creator.clone())
}

fn is_authorized_split_contract(env: &Env, caller: &Address) -> bool {
    env.storage()
        .instance()
        .get(&authorized_contract_key(caller))
        .unwrap_or(false)
}

fn require_authorized_split_contract(env: &Env, caller: &Address) {
    assert!(
        is_authorized_split_contract(env, caller),
        "unauthorized split contract"
    );
    caller.require_auth();
}

fn require_admin(env: &Env) -> Address {
    let admin: Address = env
        .storage()
        .instance()
        .get(&admin_key())
        .expect("not initialized");
    admin.require_auth();
    admin
}

/// Publish a structured event when a creator's created-invoice metrics update.
fn dashboard_record_created(env: &Env, creator: &Address, invoice_count: u64, total_volume: i128) {
    env.events().publish(
        (
            symbol_short!("dash"),
            symbol_short!("created"),
            creator.clone(),
        ),
        (invoice_count, total_volume),
    );
}

/// Publish a structured event when a creator's released-invoice metrics update.
fn dashboard_record_released(
    env: &Env,
    creator: &Address,
    released_count: u64,
    released_volume: i128,
) {
    env.events().publish(
        (
            symbol_short!("dash"),
            symbol_short!("released"),
            creator.clone(),
        ),
        (released_count, released_volume),
    );
}

/// Publish a structured event when a creator's refunded-invoice count updates.
fn dashboard_record_refunded(env: &Env, creator: &Address, refunded_count: u64) {
    env.events().publish(
        (
            symbol_short!("dash"),
            symbol_short!("refunded"),
            creator.clone(),
        ),
        refunded_count,
    );
}

#[contract]
pub struct DashboardContract;

#[contractimpl]
impl DashboardContract {
    pub fn initialize(env: Env, admin: Address, split_contract: Address) {
        assert!(
            !env.storage().instance().has(&admin_key()),
            "already initialized"
        );
        env.storage().instance().set(&admin_key(), &admin);
        env.storage()
            .instance()
            .set(&authorized_contract_key(&split_contract), &true);
    }

    /// Register an additional split contract instance (e.g. factory-deployed).
    /// Only the dashboard admin may authorize new split contracts.
    pub fn register_split_contract(env: Env, split_contract: Address) {
        require_admin(&env);

        env.storage()
            .instance()
            .set(&authorized_contract_key(&split_contract), &true);

        env.events().publish(
            (symbol_short!("dash"), symbol_short!("register")),
            split_contract,
        );
    }

    /// Authorize another Split contract. Requires admin authorization.
    pub fn set_authorized_contract(env: Env, split_contract: Address) {
        require_admin(&env);

        env.storage()
            .instance()
            .set(&authorized_contract_key(&split_contract), &true);

        env.events().publish(
            (symbol_short!("dash"), symbol_short!("set_auth")),
            split_contract,
        );
    }

    /// Remove one Split registration. Requires admin authorization.
    pub fn revoke_split_contract(env: Env, split_contract: Address) {
        require_admin(&env);
        env.storage()
            .instance()
            .remove(&authorized_contract_key(&split_contract));
        env.events().publish(
            (symbol_short!("dash"), symbol_short!("revoke")),
            split_contract,
        );
    }

    /// Rotate the dashboard admin. Requires the current admin's authorization.
    pub fn set_admin(env: Env, new_admin: Address) {
        require_admin(&env);

        env.storage().instance().set(&admin_key(), &new_admin);

        env.events().publish(
            (symbol_short!("dash"), symbol_short!("set_admin")),
            new_admin,
        );
    }

    pub fn get_admin(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&admin_key())
            .expect("not initialized")
    }

    pub fn is_authorized_split_contract(env: Env, caller: Address) -> bool {
        is_authorized_split_contract(&env, &caller)
    }

    /// Record a created invoice. A zero amount increments the count without adding volume.
    pub fn record_created(env: Env, producer: Address, creator: Address, total: i128) {
        require_authorized_split_contract(&env, &producer);
        assert!(total >= 0, "negative dashboard amount");

        let key = creator_dashboard_key(&creator);
        let mut dashboard: CreatorDashboard =
            env.storage().persistent().get(&key).unwrap_or_default();
        dashboard.invoice_count = dashboard
            .invoice_count
            .checked_add(1)
            .expect("invoice_count overflow");
        dashboard.total_volume = dashboard
            .total_volume
            .checked_add(total)
            .expect("total_volume overflow");
        env.storage().persistent().set(&key, &dashboard);
        refresh_aggregate_ttl(&env, &key);

        // Emit event so external analytics pipelines can stream metric updates
        // without polling contract storage (#107).
        dashboard_record_created(
            &env,
            &creator,
            dashboard.invoice_count,
            dashboard.total_volume,
        );
    }

    /// Record a release. A zero amount increments the count without adding volume.
    pub fn record_released(env: Env, producer: Address, creator: Address, total: i128) {
        require_authorized_split_contract(&env, &producer);
        assert!(total >= 0, "negative dashboard amount");

        let key = creator_dashboard_key(&creator);
        let mut dashboard: CreatorDashboard =
            env.storage().persistent().get(&key).unwrap_or_default();
        dashboard.released_count = dashboard
            .released_count
            .checked_add(1)
            .expect("released_count overflow");
        dashboard.released_volume = dashboard
            .released_volume
            .checked_add(total)
            .expect("released_volume overflow");
        env.storage().persistent().set(&key, &dashboard);
        refresh_aggregate_ttl(&env, &key);

        dashboard_record_released(
            &env,
            &creator,
            dashboard.released_count,
            dashboard.released_volume,
        );
    }

    /// Record a refund. A zero amount increments the count without adding volume.
    pub fn record_refunded(env: Env, producer: Address, creator: Address, total: i128) {
        require_authorized_split_contract(&env, &producer);
        assert!(total >= 0, "negative dashboard amount");

        let key = creator_dashboard_key(&creator);
        let mut dashboard: CreatorDashboard =
            env.storage().persistent().get(&key).unwrap_or_default();
        dashboard.refunded_count = dashboard
            .refunded_count
            .checked_add(1)
            .expect("refunded_count overflow");
        dashboard.refunded_volume = dashboard
            .refunded_volume
            .checked_add(total)
            .expect("refunded_volume overflow");
        env.storage().persistent().set(&key, &dashboard);
        refresh_aggregate_ttl(&env, &key);

        dashboard_record_refunded(&env, &creator, dashboard.refunded_count);
    }

    pub fn get_dashboard(env: Env, creator: Address) -> CreatorDashboard {
        env.storage()
            .persistent()
            .get(&creator_dashboard_key(&creator))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use soroban_sdk::testutils::{Address as _, Events};
    use soroban_sdk::{vec, IntoVal, Val};

    fn setup() -> (Env, DashboardContractClient<'static>, Address, Address) {
        let env = Env::default();
        env.mock_all_auths();
        let contract_id = env.register_contract(None, DashboardContract);
        let client = DashboardContractClient::new(&env, &contract_id);
        let admin = Address::generate(&env);
        let split = Address::generate(&env);
        client.initialize(&admin, &split);
        (env, client, admin, split)
    }

    fn seed_dashboard(env: &Env, creator: &Address, dashboard: &CreatorDashboard) {
        env.as_contract(&env.current_contract_address(), || {
            env.storage()
                .persistent()
                .set(&creator_dashboard_key(creator), dashboard);
        });
    }

    #[test]
    fn record_created_rejects_count_overflow_atomically() {
        let (env, client, _admin, split) = setup();
        let creator = Address::generate(&env);
        let seeded = CreatorDashboard {
            invoice_count: u64::MAX,
            total_volume: 42,
            ..Default::default()
        };
        seed_dashboard(&env, &creator, &seeded);

        let result = client.try_record_created(&split, &creator, &1);
        assert!(result.is_err());

        assert_eq!(client.get_dashboard(&creator), seeded);
        assert_eq!(env.events().all().len(), 0);
    }

    #[test]
    fn record_created_rejects_volume_overflow_atomically() {
        let (env, client, _admin, split) = setup();
        let creator = Address::generate(&env);
        let seeded = CreatorDashboard {
            invoice_count: 7,
            total_volume: i128::MAX,
            ..Default::default()
        };
        seed_dashboard(&env, &creator, &seeded);

        let result = client.try_record_created(&split, &creator, &1);
        assert!(result.is_err());

        assert_eq!(client.get_dashboard(&creator), seeded);
        assert_eq!(env.events().all().len(), 0);
    }

    #[test]
    fn record_released_rejects_count_overflow_atomically() {
        let (env, client, _admin, split) = setup();
        let creator = Address::generate(&env);
        let seeded = CreatorDashboard {
            released_count: u64::MAX,
            released_volume: 42,
            ..Default::default()
        };
        seed_dashboard(&env, &creator, &seeded);

        let result = client.try_record_released(&split, &creator, &1);
        assert!(result.is_err());

        assert_eq!(client.get_dashboard(&creator), seeded);
        assert_eq!(env.events().all().len(), 0);
    }

    #[test]
    fn record_released_rejects_volume_overflow_atomically() {
        let (env, client, _admin, split) = setup();
        let creator = Address::generate(&env);
        let seeded = CreatorDashboard {
            released_count: 7,
            released_volume: i128::MAX,
            ..Default::default()
        };
        seed_dashboard(&env, &creator, &seeded);

        let result = client.try_record_released(&split, &creator, &1);
        assert!(result.is_err());

        assert_eq!(client.get_dashboard(&creator), seeded);
        assert_eq!(env.events().all().len(), 0);
    }

    #[test]
    fn record_refunded_rejects_count_overflow_atomically() {
        let (env, client, _admin, split) = setup();
        let creator = Address::generate(&env);
        let seeded = CreatorDashboard {
            refunded_count: u64::MAX,
            refunded_volume: 42,
            ..Default::default()
        };
        seed_dashboard(&env, &creator, &seeded);

        let result = client.try_record_refunded(&split, &creator, &1);
        assert!(result.is_err());

        assert_eq!(client.get_dashboard(&creator), seeded);
        assert_eq!(env.events().all().len(), 0);
    }

    #[test]
    fn record_refunded_rejects_volume_overflow_atomically() {
        let (env, client, _admin, split) = setup();
        let creator = Address::generate(&env);
        let seeded = CreatorDashboard {
            refunded_count: 7,
            refunded_volume: i128::MAX,
            ..Default::default()
        };
        seed_dashboard(&env, &creator, &seeded);

        let result = client.try_record_refunded(&split, &creator, &1);
        assert!(result.is_err());

        assert_eq!(client.get_dashboard(&creator), seeded);
        assert_eq!(env.events().all().len(), 0);
    }

    #[test]
    fn record_created_emits_event_on_success() {
        let (env, client, _admin, split) = setup();
        let creator = Address::generate(&env);

        client.record_created(&split, &creator, &100);

        let dashboard = client.get_dashboard(&creator);
        assert_eq!(dashboard.invoice_count, 1);
        assert_eq!(dashboard.total_volume, 100);

        let events = env.events().all();
        assert_eq!(events.len(), 1);
        let (_, topics, data) = events.get(0).unwrap();
        assert_eq!(
            topics,
            vec![
                &env,
                symbol_short!("dash").into_val(&env),
                symbol_short!("created").into_val(&env),
                creator.clone().into_val(&env),
            ]
        );
        let expected: Val = (1u64, 100i128).into_val(&env);
        assert_eq!(data, expected);
    }
}
