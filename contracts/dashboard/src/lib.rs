#![no_std]

//! Dashboard contract: aggregates per-creator invoice metrics.
//!
//! The split contract calls into this contract to record invoice lifecycle
//! events. Metrics are stored per creator so the frontend can render a
//! dashboard without scanning the full invoice history.

use soroban_sdk::{
    contract, contractimpl, contracttype, symbol_short, Address, Env, Symbol, TryFromVal, Val,
};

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

/// Opt-in asset-keyed released/refunded aggregates for one creator.
///
/// Amounts are stored in the funding asset's smallest unit (i.e. the raw
/// `i128` amount passed to `record_released`/`record_refunded`), so callers
/// must apply the asset's decimal settings when displaying a human-readable
/// subtotal. This is separate from the legacy `CreatorDashboard` totals,
/// which remain raw sums across all assets.
#[contracttype]
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AssetAggregate {
    pub released_volume: i128,
    pub refunded_volume: i128,
}

/// Issue #290: Pre-#113 aggregate layout persisted before `refunded_volume` was added.
/// Used as a backwards-compatible read fallback so existing creator records decode
/// with `refunded_volume = 0` and upgrade transparently on subsequent writes.
#[contracttype]
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LegacyCreatorDashboard {
    pub invoice_count: u64,
    pub total_volume: i128,
    pub released_count: u64,
    pub refunded_count: u64,
    pub released_volume: i128,
}

impl From<LegacyCreatorDashboard> for CreatorDashboard {
    fn from(legacy: LegacyCreatorDashboard) -> Self {
        Self {
            invoice_count: legacy.invoice_count,
            total_volume: legacy.total_volume,
            released_count: legacy.released_count,
            refunded_count: legacy.refunded_count,
            released_volume: legacy.released_volume,
            refunded_volume: 0,
        }
    }
}

const AGGREGATE_TTL_LEDGERS: u32 = 240_000;

fn refresh_aggregate_ttl(env: &Env, key: &(Symbol, Address)) {
    let target = AGGREGATE_TTL_LEDGERS.min(env.storage().max_ttl());
    env.storage()
        .persistent()
        .extend_ttl(key, target / 2, target);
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

fn asset_aggregate_key(creator: &Address, asset: &Address) -> (Symbol, Address, Address) {
    (
        symbol_short!("cr_asset"),
        creator.clone(),
        asset.clone(),
    )
}

fn asset_aggregate_enabled_key(creator: &Address) -> (Symbol, Address) {
    (symbol_short!("cr_optin"), creator.clone())
}

fn is_asset_aggregate_enabled(env: &Env, creator: &Address) -> bool {
    env.storage()
        .persistent()
        .get(&asset_aggregate_enabled_key(creator))
        .unwrap_or(false)
}

/// Issue #290: Load a creator's dashboard with explicit backwards compatibility
/// for pre-#113 [`LegacyCreatorDashboard`] entries lacking `refunded_volume`.
fn load_creator_dashboard(env: &Env, creator: &Address) -> CreatorDashboard {
    let key = creator_dashboard_key(creator);
    let Some(raw) = env.storage().persistent().get::<_, Val>(&key) else {
        return CreatorDashboard::default();
    };
    if let Ok(current) = CreatorDashboard::try_from_val(env, &raw) {
        return current;
    }
    if let Ok(legacy) = LegacyCreatorDashboard::try_from_val(env, &raw) {
        return legacy.into();
    }
    panic!("corrupt creator dashboard record");
}

fn is_authorized_split_contract(env: &Env, caller: &Address) -> bool {
    env.storage()
        .persistent()
        .get(&asset_aggregate_enabled_key(creator))
        .unwrap_or(false)
}

fn refresh_asset_aggregate_ttl(env: &Env, key: &(Symbol, Address, Address)) {
    let target = AGGREGATE_TTL_LEDGERS.min(env.storage().max_ttl());
    env.storage()
        .persistent()
        .extend_ttl(key, target / 2, target);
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

/// Shared enrollment mutation: authenticate the admin and mark the split
/// contract as authorized. Both public enrollment entry points delegate here
/// so validation and storage setup cannot diverge.
fn authorize_split_contract(env: &Env, split_contract: &Address) {
    require_admin(env);
    env.storage()
        .instance()
        .set(&authorized_contract_key(split_contract), &true);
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
        assert!(
            split_contract.is_contract(),
            "split contract must be a contract address"
        );
        env.storage().instance().set(&admin_key(), &admin);
        env.storage()
            .instance()
            .set(&authorized_contract_key(&split_contract), &true);
    }

    /// Register an additional split contract instance (e.g. factory-deployed).
    /// Only the dashboard admin may authorize new split contracts.
    pub fn register_split_contract(env: Env, split_contract: Address) {
        authorize_split_contract(&env, &split_contract);

        env.events().publish(
            (symbol_short!("dash"), symbol_short!("register")),
            split_contract,
        );
    }

    /// Authorize another Split contract. Requires admin authorization.
    pub fn set_authorized_contract(env: Env, split_contract: Address) {
        authorize_split_contract(&env, &split_contract);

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

    /// Opt a creator into asset-keyed released/refunded aggregates.
    ///
    /// Legacy `CreatorDashboard` totals are unaffected and remain readable.
    pub fn enable_asset_aggregates(env: Env, creator: Address) {
        creator.require_auth();
        let key = asset_aggregate_enabled_key(&creator);
        env.storage().persistent().set(&key, &true);
        refresh_aggregate_ttl(&env, &key);
    }

    /// Whether a creator has opted into asset-keyed aggregates.
    pub fn is_asset_aggregates_enabled(env: Env, creator: Address) -> bool {
        is_asset_aggregate_enabled(&env, &creator)
    }

    /// Read the asset-keyed released/refunded aggregates for a creator and asset.
    ///
    /// Amounts are in the funding asset's smallest unit (raw `i128` amounts).
    /// Returns zeroed aggregates when the creator has not opted in or has no
    /// recorded activity for the asset.
    pub fn get_asset_aggregate(env: Env, creator: Address, asset: Address) -> AssetAggregate {
        env.storage()
            .persistent()
            .get(&asset_aggregate_key(&creator, &asset))
            .unwrap_or_default()
    }

    /// Record a created invoice. A zero amount increments the count without adding volume.
    pub fn record_created(env: Env, producer: Address, creator: Address, total: i128) {
        require_authorized_split_contract(&env, &producer);
        assert!(total >= 0, "negative dashboard amount");

        let key = creator_dashboard_key(&creator);
        let mut dashboard = load_creator_dashboard(&env, &creator);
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
    ///
    /// When the creator has opted into asset-keyed aggregates, the amount is
    /// also added to the aggregate for `asset` (in the asset's smallest unit).
    pub fn record_released(
        env: Env,
        producer: Address,
        creator: Address,
        total: i128,
        asset: Option<Address>,
    ) {
        require_authorized_split_contract(&env, &producer);
        assert!(total >= 0, "negative dashboard amount");

        let key = creator_dashboard_key(&creator);
        let mut dashboard = load_creator_dashboard(&env, &creator);
        dashboard.released_count = dashboard
            .released_count
            .checked_add(1)
            .expect("released_count overflow");
        dashboard.released_volume = dashboard
            .released_volume
     
        if let Some(asset) = asset {
            if is_asset_aggregate_enabled(&env, &creator) {
                let akey = asset_aggregate_key(&creator, &asset);
                let mut agg: AssetAggregate =
                    env.storage().persistent().get(&akey).unwrap_or_default();
                agg.released_volume = agg
                    .released_volume
                    .checked_add(total)
                    .expect("released_volume overflow");
                env.storage().persistent().set(&akey, &agg);
                refresh_asset_aggregate_ttl(&env, &akey);
            }
        }

        dashboard_record_released(
            &env,
            &creator,
            dashboard.released_count,
            dashboard.released_volume,
        );
    }

    /// Record a refund. A zero amount increments the count without adding volume.
    ///
    /// When the creator has opted into asset-keyed aggregates, the amount is
    /// also added to the aggregate for `asset` (in the asset's smallest unit).
    pub fn record_refunded(
        env: Env,
        producer: Address,
        creator: Address,
        total: i128,
        asset: Option<Address>,
    ) {
        require_authorized_split_contract(&env, &producer);
        assert!(total >= 0, "negative dashboard amount");

        let key = creator_dashboard_key(&creator);
        let mut dashboard = load_creator_dashboard(&env, &creator);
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

        if let Some(asset) = asset {
            if is_asset_aggregate_enabled(&env, &creator) {
                let akey = asset_aggregate_key(&creator, &asset);
                let mut agg: AssetAggregate =
                    env.storage().persistent().get(&akey).unwrap_or_default();
                agg.refunded_volume = agg
                    .refunded_volume
                    .checked_add(total)
                    .expect("refunded_volume overflow");
                env.storage().persistent().set(&akey, &agg);
                refresh_asset_aggregate_ttl(&env, &akey);
            }
        }

        dashboard_record_refunded(&env, &creator, dashboard.refunded_count);
    }

    /// Read the legacy creator dashboard aggregate.
    pub fn get_dashboard(env: Env, creator: Address) -> CreatorDashboard {
        env.storage()
            .persistent()
            .get(&creator_dashboard_key(&creator))
            .unwrap_or_default()
    }
    /// Read the aggregated dashboard for `creator`, transparently upgrading
    /// pre-#113 legacy records with `refunded_volume = 0`.
    pub fn get_creator_dashboard(env: Env, creator: Address) -> CreatorDashboard {
        load_creator_dashboard(&env, &creator)
    }

    /// Read the legacy creator dashboard aggregate.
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
    use soroban_sdk::testutils::{Address as _, Events as _};
    use soroban_sdk::{vec, IntoVal, Val};

    fn setup(env: &Env) -> (Address, Address, Address) {
        let admin = Address::generate(env);
        let producer = Address::generate(env);
        let creator = Address::generate(env);
        let dashboard_id = env.register(DashboardContract, ());
        let client = DashboardContractClient::new(env, &dashboard_id);
        client.initialize(&admin, &producer);
        (dashboard_id, producer, creator)
    }

    #[test]
    fn separate_dashboard_instances_keep_aggregates_isolated() {
        let env = Env::default();
        env.mock_all_auths();

        let admin = Address::generate(&env);
        let producer = Address::generate(&env);
        let creator = Address::generate(&env);

        let dashboard_a_id = env.register(DashboardContract, ());
        let dashboard_b_id = env.register(DashboardContract, ());
        let dashboard_a = DashboardContractClient::new(&env, &dashboard_a_id);
        let dashboard_b = DashboardContractClient::new(&env, &dashboard_b_id);

        dashboard_a.initialize(&admin, &producer);
        dashboard_b.initialize(&admin, &producer);

        // Record against dashboard A only.
        dashboard_a.record_created(&producer, &creator, &1_000);
        dashboard_a.record_released(&producer, &creator, &400);
        dashboard_a.record_refunded(&producer, &creator, &100);

        // Dashboard A reflects the recorded aggregates.
        let a_view = dashboard_a.get_creator_dashboard(&creator);
        assert_eq!(a_view.invoice_count, 1);
        assert_eq!(a_view.total_volume, 1_000);
        assert_eq!(a_view.released_count, 1);
        assert_eq!(a_view.released_volume, 400);
        assert_eq!(a_view.refunded_count, 1);
        assert_eq!(a_view.refunded_volume, 100);

        // Dashboard B, configured against the same producer, remains untouched.
        let b_view = dashboard_b.get_creator_dashboard(&creator);
        assert_eq!(b_view, CreatorDashboard::default());

        // Events emitted by dashboard A are attributed to dashboard A's contract id.
        let events = env.events().all();
        let mut a_events = 0u32;
        let mut b_events = 0u32;
        for (contract_id, topics, data) in events.iter() {
            if contract_id == dashboard_a_id {
                a_events += 1;
                let expected_topics: soroban_sdk::Vec<Val> = vec![
                    &env,
                    symbol_short!("dash").into_val(&env),
                    symbol_short!("created").into_val(&env),
                    creator.clone().into_val(&env),
                ];
                if topics == expected_topics {
                    let expected_data: Val = (1u64, 1_000i128).into_val(&env);
                    assert_eq!(data, expected_data);
                }
            } else if contract_id == dashboard_b_id {
                b_events += 1;
            }
        }
        assert_eq!(a_events, 3);
        assert_eq!(b_events, 0);
    }
}
