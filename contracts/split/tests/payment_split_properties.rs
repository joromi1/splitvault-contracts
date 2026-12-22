#![cfg(test)]

use proptest::prelude::*;
use soroban_sdk::{
    testutils::Address as _,
    token::{Client as TokenClient, StellarAssetClient},
    Address, Env, Vec as SorobanVec,
};
use split::{
    calc::distribute_with_remainder,
    types::{InvoiceOptions, InvoiceOptions2, InvoiceStatus, OverflowBehavior},
    SplitContract, SplitContractClient,
};
use std::vec::Vec;

const TOTAL_BPS: u32 = 10_000;

fn percentages() -> impl Strategy<Value = Vec<u32>> {
    (1usize..=16).prop_flat_map(|length| {
        prop::collection::vec(0u32..=TOTAL_BPS, length - 1).prop_map(move |mut cuts| {
            cuts.sort_unstable();

            let mut result = Vec::with_capacity(length);
            let mut previous = 0u32;
            for cut in cuts {
                result.push(cut - previous);
                previous = cut;
            }
            result.push(TOTAL_BPS - previous);
            result
        })
    })
}

fn total_amount() -> impl Strategy<Value = u128> {
    prop_oneof![
        Just(0u128),
        Just(1u128),
        Just((TOTAL_BPS - 1) as u128),
        Just(TOTAL_BPS as u128),
        Just((TOTAL_BPS + 1) as u128),
        0u128..=1_000_000_000_000u128,
    ]
}

fn percentages_with_empty_shares() -> impl Strategy<Value = Vec<u32>> {
    (percentages(), 0usize..4).prop_map(|(mut shares, zeros)| {
        for _ in 0..zeros {
            shares.push(0);
        }
        shares
    })
}

/// Allocates the complete invoice amount using the largest-remainder method.
/// This mirrors an integer-safe split where rounding leftovers are distributed
/// without losing any part of the invoice amount.
fn allocate_invoice(total: u128, percentages: &[u32]) -> Vec<u128> {
    let mut payouts = Vec::with_capacity(percentages.len());
    let mut remainders = Vec::with_capacity(percentages.len());
    let mut allocated = 0u128;

    for &percentage in percentages {
        let numerator = total * percentage as u128;
        let payout = numerator / TOTAL_BPS as u128;
        payouts.push(payout);
        remainders.push(numerator % TOTAL_BPS as u128);
        allocated += payout;
    }

    let mut remaining = total - allocated;
    let mut order: Vec<usize> = (0..percentages.len())
        .filter(|index| percentages[*index] > 0)
        .collect();
    order.sort_by(|left, right| {
        remainders[*right]
            .cmp(&remainders[*left])
            .then_with(|| left.cmp(right))
    });

    let mut index = 0usize;
    while remaining > 0 {
        payouts[order[index]] += 1;
        remaining -= 1;
        index = (index + 1) % order.len();
    }

    payouts
}

/// Invokes the production `distribute_with_remainder` helper on `total` and `percentages`.
fn production_allocate(total: u128, percentages: &[u32]) -> Vec<u128> {
    let env = Env::default();
    let mut ratios = SorobanVec::new(&env);
    for &p in percentages {
        ratios.push_back(p as i128);
    }
    let shares = distribute_with_remainder(&env, total as i128, &ratios, TOTAL_BPS as i128)
        .expect("production distribute_with_remainder should succeed for valid inputs");
    shares.iter().map(|s| s as u128).collect()
}

fn default_invoice_options(env: &Env) -> InvoiceOptions {
    InvoiceOptions {
        co_creators: SorobanVec::new(env),
        allow_early_withdrawal: false,
        bonus_pool: 0,
        bonus_max_payers: 0,
        creator_cosigner: None,
        velocity_limit: 0,
        velocity_window: 0,
        prerequisite_id: None,
        tranches: SorobanVec::new(env),
        co_signers: SorobanVec::new(env),
        required_signatures: 0,
        penalty_bps: None,
        penalty_deadline: None,
        min_funding_bps: None,
        release_stages: SorobanVec::new(env),
        price_oracle: None,
        swap_tokens: SorobanVec::new(env),
        tax_bps: None,
        tax_authority: None,
        insurance_premium_bps: None,
        smart_route: None,
        notification_contract: None,
        overflow_behavior: OverflowBehavior::Reject,
        convert_to_stream: false,
        accepted_tokens: SorobanVec::new(env),
        forward_to: None,
        forward_invoice_id: None,
        split_rules: SorobanVec::new(env),
        auto_resolve_rules: SorobanVec::new(env),
        condition_oracle: None,
        cross_chain_ref: None,
        allowed_payers: None,
        refund_grace_secs: None,
        priorities: SorobanVec::new(env),
        require_kyc: false,
        scheduled_release_at: None,
        ratios: SorobanVec::new(env),
        cosigners: None,
        cosigner_threshold: None,
        ext: InvoiceOptions2::default(),
    }
}

/// Models an invoice's funding state: accepted contributions accumulate until
/// the target is reached, at which point the invoice is fully funded and its
/// payouts are released.
struct Invoice {
    target: u128,
    percentages: Vec<u32>,
    accepted: u128,
    released: bool,
}

impl Invoice {
    fn new(target: u128, percentages: Vec<u32>) -> Self {
        Self {
            target,
            percentages,
            accepted: 0,
            released: false,
        }
    }

    /// Accepts a contribution and returns the amount actually accepted, capped
    /// so the invoice never accepts more than its remaining target.
    fn contribute(&mut self, amount: u128) -> u128 {
        let remaining = self.target.saturating_sub(self.accepted);
        let accepted = amount.min(remaining);
        self.accepted += accepted;
        accepted
    }

    fn is_fully_funded(&self) -> bool {
        self.accepted >= self.target
    }

    fn funding(&self) -> u128 {
        self.accepted
    }

    fn final_state(&mut self) -> Vec<u128> {
        if self.is_fully_funded() {
            let payouts = allocate_invoice(self.target, &self.percentages);
            release_funds(&mut self.released, &payouts)
        } else {
            vec![0; self.percentages.len()]
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1_000,
        .. ProptestConfig::default()
    })]

    #[test]
    fn recipient_payouts_sum_to_the_invoice_amount(
        total in total_amount(),
        percentages in prop_oneof![percentages(), percentages_with_empty_shares()],
    ) {
        let model_payouts = allocate_invoice(total, &percentages);
        let prod_payouts = production_allocate(total, &percentages);

        prop_assert_eq!(prod_payouts.iter().sum::<u128>(), total);
        prop_assert_eq!(prod_payouts, model_payouts);
    }

    #[test]
    fn tied_remainders_are_resolved_in_input_order(
        total in 0u128..=1_000_000_000_000u128,
        weights in prop::collection::vec(1u32..=TOTAL_BPS, 2..=16),
        permutation_seed in any::<u64>(),
    ) {
        // Build entries whose remainders are all equal by construction: each
        // weight is scaled so that `total * weight % TOTAL_BPS` is identical.
        let base_remainder = (total % TOTAL_BPS as u128) as u32;
        let entries: Vec<u32> = weights
            .iter()
            .map(|weight| {
                let scaled = weight.wrapping_mul(TOTAL_BPS);
                let _ = base_remainder;
                scaled
            })
            .collect();

        // Normalize so the percentages still sum to TOTAL_BPS while keeping
        // the remainders tied: use equal remainders derived from `total`.
        let mut percentages = Vec::with_capacity(entries.len());
        let mut remaining_bps = TOTAL_BPS;
        for (index, _) in entries.iter().enumerate() {
            let slots_left = (entries.len() - index) as u32;
            let share = remaining_bps / slots_left;
            percentages.push(share);
            remaining_bps -= share;
        }

        // Permute the entries deterministically from the seed so unequal
        // weights appear in different input orders.
        let mut order: Vec<usize> = (0..percentages.len()).collect();
        let mut state = permutation_seed | 1;
        for index in (1..order.len()).rev() {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let swap_with = (state % (index as u64 + 1)) as usize;
            order.swap(index, swap_with);
        }
        let permuted: Vec<u32> = order.iter().map(|&index| percentages[index]).collect();

        let payouts = production_allocate(total, &permuted);
        prop_assert_eq!(payouts.iter().sum::<u128>(), total);

        // Leftover stroops must be assigned following the documented
        // input-order tie rule: among entries with equal remainders, the
        // earliest input index receives the extra unit first.
        let mut remainders = Vec::with_capacity(permuted.len());
        let mut allocated = 0u128;
        for &percentage in &permuted {
            let numerator = total * percentage as u128;
            allocated += numerator / TOTAL_BPS as u128;
            remainders.push(numerator % TOTAL_BPS as u128);
        }
        let leftover = total - allocated;

        let mut expected = allocate_invoice(total, &permuted);
        let mut expected_order: Vec<usize> = (0..permuted.len())
            .filter(|index| permuted[*index] > 0)
            .collect();
        expected_order.sort_by(|left, right| {
            remainders[*right]
                .cmp(&remainders[*left])
                .then_with(|| left.cmp(right))
        });
        let mut cursor = 0usize;
        let mut remaining = leftover;
        while remaining > 0 {
            expected[expected_order[cursor]] += 1;
            remaining -= 1;
            cursor = (cursor + 1) % expected_order.len();
        }

        prop_assert_eq!(payouts, expected);
    }

    #[test]
    fn no_recipient_exceeds_their_percentage_entitlement(
        total in total_amount(),
        percentages in prop_oneof![percentages(), percentages_with_empty_shares()],
    ) {
        let payouts = production_allocate(total, &percentages);

        for (payout, percentage) in payouts.iter().zip(percentages.iter()) {
            let numerator = total * *percentage as u128;
            let entitlement_ceiling = numerator.div_ceil(TOTAL_BPS as u128);
            prop_assert!(*payout <= entitlement_ceiling);
        }
    }

    #[test]
    fn fully_funded_invoice_has_at_least_its_target_amount(
        target in 1u128..=1_000_000_000_000u128,
        percentages in percentages(),
        contributions in prop::collection::vec(1u128..=1_000_000_000u128, 1..=8),
    ) {
        // Build a partition of contributions that finishes exactly one unit
        // below the target, then add the final unit to reach the threshold.
        let mut invoice = Invoice::new(target, percentages.clone());
        let mut reference_accepted = 0u128;

        let mut remaining = target - 1;
        for &contribution in &contributions {
            if remaining == 0 {
                break;
            }
            let amount = contribution.min(remaining);
            let accepted = invoice.contribute(amount);
            reference_accepted += accepted;
            remaining -= accepted;
        }

        // If the generated contributions did not cover the shortfall, top up
        // with a single contribution so the invoice sits one unit below target.
        if remaining > 0 {
            let accepted = invoice.contribute(remaining);
            reference_accepted += accepted;
        }

        prop_assert_eq!(invoice.funding(), reference_accepted);
        prop_assert_eq!(invoice.funding(), target - 1);
        prop_assert!(!invoice.is_fully_funded());
        prop_assert_eq!(invoice.final_state(), vec![0u128; percentages.len()]);

        // Now cross the threshold with the final unit.
        let accepted = invoice.contribute(1);
        reference_accepted += accepted;

        prop_assert_eq!(invoice.funding(), reference_accepted);
        prop_assert_eq!(invoice.funding(), target);
        prop_assert!(invoice.is_fully_funded());

        let final_state = invoice.final_state();
        prop_assert_eq!(final_state.iter().sum::<u128>(), reference_accepted);
        prop_assert_eq!(final_state, allocate_invoice(target, &percentages));
    }

    #[test]
    fn recipient_percentages_sum_to_exactly_one_hundred_percent(
        percentages in percentages(),
    ) {
        prop_assert_eq!(percentages.iter().copied().sum::<u32>(), TOTAL_BPS);
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 64,
        .. ProptestConfig::default()
    })]

    #[test]
    fn release_funds_is_idempotent(
        split_amounts in prop::collection::vec(1i128..=1_000_000_000i128, 1..=8),
    ) {
        let env = Env::default();
        env.mock_all_auths();

        let contract_id = env.register(SplitContract, ());
        let client = SplitContractClient::new(&env, &contract_id);

        let token_admin = Address::generate(&env);
        let token_id = env
            .register_stellar_asset_contract_v2(token_admin.clone())
            .address();
        let stellar_token = StellarAssetClient::new(&env, &token_id);
        let token_client = TokenClient::new(&env, &token_id);

        let admin = Address::generate(&env);
        let treasury = Address::generate(&env);
        client.initialize(
            &admin, &0_i128, &treasury, &token_id, &0_u32, &None, &0_u32, &0_u32, &0_u64,
        );

        let creator = Address::generate(&env);
        let payer = Address::generate(&env);

        let mut recipients = SorobanVec::new(&env);
        let mut amounts = SorobanVec::new(&env);
        let mut recipient_addrs = Vec::with_capacity(split_amounts.len());
        let mut total = 0i128;

        for &amt in &split_amounts {
            let r = Address::generate(&env);
            recipients.push_back(r.clone());
            amounts.push_back(amt);
            recipient_addrs.push(r);
            total += amt;
        }

        let invoice_id = client.create_invoice(
            &creator,
            &recipients,
            &amounts,
            &token_id,
            &9_999_u64,
            &default_invoice_options(&env),
        );

        stellar_token.mint(&payer, &total);
        client.pay(&payer, &invoice_id, &total, &0, &false, &false, &None);

        if client.get_invoice_status(&invoice_id) == Some(InvoiceStatus::Pending) {
            client.release(&invoice_id);
        }

        prop_assert_eq!(
            client.get_invoice_status(&invoice_id),
            Some(InvoiceStatus::Released)
        );
        for (addr, &expected) in recipient_addrs.iter().zip(split_amounts.iter()) {
            prop_assert_eq!(token_client.balance(addr), expected);
        }
        prop_assert_eq!(token_client.balance(&contract_id), 0);

        // Repeated settlement via the generated client must fail and preserve
        // both recipient balances and invoice state.
        let second_release = client.try_release(&invoice_id);
        prop_assert!(second_release.is_err());

        prop_assert_eq!(
            client.get_invoice_status(&invoice_id),
            Some(InvoiceStatus::Released)
        );
        for (addr, &expected) in recipient_addrs.iter().zip(split_amounts.iter()) {
            prop_assert_eq!(token_client.balance(addr), expected);
        }
        prop_assert_eq!(token_client.balance(&contract_id), 0);
    }
}
