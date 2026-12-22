pub mod error;
pub mod ifrs15;
pub mod math;
pub mod pricing;
pub mod saas;

#[cfg(test)]
mod tests {
    use crate::ifrs15::*;
    use crate::pricing::*;
    use crate::saas::*;

    #[test]
    fn test_tier_price_graduated_and_volume() {
        let tiers = r#"[
            {"min_qty":1,"max_qty":100,"unit_price_cents":1000},
            {"min_qty":101,"max_qty":500,"unit_price_cents":800},
            {"min_qty":501,"max_qty":null,"unit_price_cents":600}
        ]"#;
        let g = tier_price(150, tiers, "graduated").unwrap();
        assert_eq!(g.total_cents, 100 * 1000 + 50 * 800);
        assert_eq!(g.marginal_unit_price_cents, 800);

        let v = tier_price(150, tiers, "volume").unwrap();
        assert_eq!(v.total_cents, 150 * 800);
        assert_eq!(v.marginal_unit_price_cents, 800);
    }

    #[test]
    fn test_bundle_allocate_exact_reconciliation() {
        let items = r#"[
            {"sku":"CORE","qty":1,"list_unit_price_cents":10000},
            {"sku":"ADDON","qty":2,"list_unit_price_cents":5000},
            {"sku":"SUP","qty":1,"list_unit_price_cents":10000}
        ]"#;
        let r = bundle_allocate(25000, items).unwrap();
        let sum: i64 = r.allocations.iter().map(|a| a.allocated_cents).sum();
        assert_eq!(sum, 25000);
        assert_eq!(r.total_discount_cents, 5000);
    }

    #[test]
    fn test_promo_resolve_deterministic() {
        let promos = r#"[
            {"id":"VIP20","kind":"percent_bps","value":2000,"priority":1,"stackable":false,"min_spend_cents":50000},
            {"id":"EARLY10","kind":"percent_bps","value":1000,"priority":2,"stackable":true,"exclusive_group":"G1"},
            {"id":"PARTNER15","kind":"percent_bps","value":1500,"priority":3,"stackable":true,"exclusive_group":"G1"},
            {"id":"FLAT5K","kind":"fixed_cents","value":5000,"priority":4,"stackable":true}
        ]"#;
        // Base 100,000: VIP20 gives 20,000; stackable EARLY10 (10,000) + FLAT5K (5,000) = 15,000
        let r = promo_resolve(100_000, promos).unwrap();
        assert_eq!(r.strategy, "best_non_stackable");
        assert_eq!(r.final_price_cents, 80_000);
        assert_eq!(r.applied_promos[0].id, "VIP20");
    }

    #[test]
    fn test_ifrs15_five_step_and_ssp_and_schedule() {
        let c = r#"{
            "contract_id":"C-2026-001",
            "approved":true,"rights_identifiable":true,"payment_terms_identifiable":true,
            "commercial_substance":true,"collectibility_probable":true,
            "fixed_consideration_cents":1200000,"variable_constrained_cents":50000,
            "payable_to_customer_cents":0,"financing_component_cents":0,
            "obligations":[
                {"id":"SAAS","distinct":true,"pattern":"over_time","ssp_cents":1000000},
                {"id":"IMPL","distinct":true,"pattern":"point_in_time","ssp_cents":400000}
            ]
        }"#;
        let a = ifrs15_assess(c).unwrap();
        assert!(a.step1_contract_valid);
        assert_eq!(a.step3_transaction_price_cents, 1_250_000);

        let ssp = ssp_allocate(
            1_250_000,
            r#"[{"id":"SAAS","ssp_cents":1000000,"ssp_method":"observable","pattern":"over_time"},{"id":"IMPL","ssp_cents":400000,"ssp_method":"adjusted_market","pattern":"point_in_time"}]"#,
        )
        .unwrap();
        let sum: i64 = ssp.allocations.iter().map(|x| x.allocated_cents).sum();
        assert_eq!(sum, 1_250_000);

        let sched = rev_schedule(ssp.allocations[0].allocated_cents, 12, "straight_line", 1, "[]").unwrap();
        assert_eq!(sched.total_recognized_cents, ssp.allocations[0].allocated_cents);
        assert_eq!(sched.schedule.last().unwrap().ending_deferred_cents, 0);
    }

    #[test]
    fn test_contract_balance_var_rebate_cutoff() {
        let cb = contract_balance(0, 120_000, 40_000, 0, 0).unwrap();
        assert_eq!(cb.closing_contract_liability_cents, 80_000);
        assert_eq!(cb.opening_liability_satisfied_cents, 40_000);

        let vc = var_consideration(
            r#"[{"amount_cents":100000,"prob_bps":5000},{"amount_cents":50000,"prob_bps":3000},{"amount_cents":0,"prob_bps":2000}]"#,
            "expected_value",
            8000,
        )
        .unwrap();
        assert_eq!(vc.unconstrained_cents, 65_000);
        assert_eq!(vc.constrained_cap_cents, 50_000);
        assert_eq!(vc.recognized_estimate_cents, 50_000);
        assert!(vc.reversal_risk_capped);

        let rt = rebate_trueup(
            1_200_000,
            1_150_000,
            24_000,
            r#"[{"min_volume_cents":500000,"rebate_bps":200},{"min_volume_cents":1000000,"rebate_bps":500}]"#,
        )
        .unwrap();
        assert_eq!(rt.applicable_rebate_bps, 500);
        assert_eq!(rt.target_rebate_accrual_cents, 60_000);
        assert_eq!(rt.trueup_adjustment_cents, 36_000);

        let co = rev_cutoff(100_000, "2026-01-15", "2026-03-14").unwrap();
        let sum: i64 = co.months.iter().map(|m| m.allocated_cents).sum();
        assert_eq!(sum, 100_000);
        assert_eq!(co.month_count, 3);
        assert_eq!(co.total_days, 17 + 28 + 14);
    }

    #[test]
    fn test_saas_unit_economics() {
        let wf = mrr_waterfall(
            r#"[{"customer_id":"A","mrr_cents":10000},{"customer_id":"B","mrr_cents":20000},{"customer_id":"C","mrr_cents":15000}]"#,
            r#"[{"customer_id":"A","mrr_cents":14000},{"customer_id":"B","mrr_cents":15000},{"customer_id":"D","mrr_cents":12000},{"customer_id":"E","mrr_cents":8000}]"#,
            r#"["E"]"#,
        )
        .unwrap();
        assert_eq!(wf.beginning_mrr_cents, 45_000);
        assert_eq!(wf.new_mrr_cents, 12_000);
        assert_eq!(wf.reactivation_mrr_cents, 8_000);
        assert_eq!(wf.expansion_mrr_cents, 4_000);
        assert_eq!(wf.contraction_mrr_cents, 5_000);
        assert_eq!(wf.churn_mrr_cents, 15_000);
        assert_eq!(wf.ending_mrr_cents, 49_000);
        assert_eq!(wf.beginning_mrr_cents + wf.net_new_mrr_cents, wf.ending_mrr_cents);

        let ng = nrr_grr(1_000_000, 180_000, 30_000, 50_000).unwrap();
        assert_eq!(ng.grr_pct, 92.0);
        assert_eq!(ng.nrr_pct, 110.0);

        let ltv = customer_ltv(100_000, 8000, 200, 1200).unwrap();
        assert_eq!(ltv.simple_ltv_cents, 4_000_000);
        assert!(ltv.discounted_ltv_cents < ltv.simple_ltv_cents);

        let cac = cac_payback(6_000_000, 10, 100_000, 8000, 200).unwrap();
        assert_eq!(cac.cac_cents, 600_000);
        assert_eq!(cac.payback_months, 7.5);
        assert_eq!(cac.health_band, "ELITE");

        let coh = cohort_retention(
            r#"[{"period":0,"customers":100,"mrr_cents":1000000},{"period":1,"customers":95,"mrr_cents":980000},{"period":2,"customers":92,"mrr_cents":970000}]"#,
        )
        .unwrap();
        assert_eq!(coh.final_logo_retention_pct, 92.0);
        assert_eq!(coh.final_revenue_retention_pct, 97.0);
    }

    #[test]
    fn test_invalid_inputs_error() {
        assert!(tier_price(0, "[]", "graduated").is_err());
        assert!(bundle_allocate(-1, "[]").is_err());
        assert!(promo_resolve(0, "[]").is_err());
        assert!(ssp_allocate(100, "[]").is_err());
        assert!(rev_schedule(100, 0, "straight_line", 1, "[]").is_err());
        assert!(contract_balance(10, 10, 0, 0, 0).is_err());
        assert!(var_consideration(r#"[{"amount_cents":10,"prob_bps":5000}]"#, "expected_value", 8000).is_err());
        assert!(rev_cutoff(100, "2026-03-01", "2026-02-01").is_err());
        assert!(nrr_grr(100, 0, 60, 50).is_err());
        assert!(cohort_retention(r#"[{"period":0,"customers":10,"mrr_cents":100}]"#).is_err());
    }
}
