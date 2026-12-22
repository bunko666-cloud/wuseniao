use pgrx::prelude::*;
use pgrx::JsonB;
use serde::Serialize;
use wuseniao_core::{
    error::WsnError,
    ifrs15::{
        contract_balance, ifrs15_assess, rebate_trueup, rev_cutoff, rev_schedule, ssp_allocate,
        var_consideration,
    },
    pricing::{bundle_allocate, promo_resolve, tier_price},
    saas::{cac_payback, cohort_retention, customer_ltv, mrr_waterfall, nrr_grr},
};

::pgrx::pg_module_magic!();

#[inline]
fn invalid_param(fn_name: &str, msg: impl std::fmt::Display) -> ! {
    ereport!(
        PgLogLevel::ERROR,
        PgSqlErrorCode::ERRCODE_INVALID_PARAMETER_VALUE,
        format!("{fn_name}: {msg}")
    );
    unreachable!()
}

fn to_jsonb<T: Serialize>(fn_name: &str, res: Result<T, WsnError>) -> JsonB {
    match res {
        Ok(v) => JsonB(serde_json::to_value(v).unwrap_or_else(|e| invalid_param(fn_name, e))),
        Err(e) => invalid_param(fn_name, e),
    }
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_tier_price(quantity: i64, tiers_json: &str, mode: &str) -> JsonB {
    to_jsonb("wsn_tier_price", tier_price(quantity, tiers_json, mode))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_bundle_allocate(bundle_price_cents: i64, items_json: &str) -> JsonB {
    to_jsonb("wsn_bundle_allocate", bundle_allocate(bundle_price_cents, items_json))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_promo_resolve(base_price_cents: i64, promos_json: &str) -> JsonB {
    to_jsonb("wsn_promo_resolve", promo_resolve(base_price_cents, promos_json))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_ifrs15_assess(contract_json: &str) -> JsonB {
    to_jsonb("wsn_ifrs15_assess", ifrs15_assess(contract_json))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_ssp_allocate(transaction_price_cents: i64, obligations_json: &str) -> JsonB {
    to_jsonb("wsn_ssp_allocate", ssp_allocate(transaction_price_cents, obligations_json))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_rev_schedule(
    allocated_cents: i64,
    periods: i32,
    pattern: &str,
    recognition_period: i32,
    weights_json: &str,
) -> JsonB {
    to_jsonb(
        "wsn_rev_schedule",
        rev_schedule(allocated_cents, periods, pattern, recognition_period, weights_json),
    )
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_contract_balance(
    opening_asset_cents: i64,
    opening_liability_cents: i64,
    recognized_rev_cents: i64,
    billed_cents: i64,
    cash_collected_cents: i64,
) -> JsonB {
    to_jsonb(
        "wsn_contract_balance",
        contract_balance(
            opening_asset_cents,
            opening_liability_cents,
            recognized_rev_cents,
            billed_cents,
            cash_collected_cents,
        ),
    )
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_var_consideration(
    scenarios_json: &str,
    method: &str,
    constraint_prob_bps: i32,
) -> JsonB {
    to_jsonb(
        "wsn_var_consideration",
        var_consideration(scenarios_json, method, constraint_prob_bps),
    )
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_rebate_trueup(
    ytd_billed_cents: i64,
    ytd_recognized_cents: i64,
    prior_rebate_accrual_cents: i64,
    rebate_tiers_json: &str,
) -> JsonB {
    to_jsonb(
        "wsn_rebate_trueup",
        rebate_trueup(
            ytd_billed_cents,
            ytd_recognized_cents,
            prior_rebate_accrual_cents,
            rebate_tiers_json,
        ),
    )
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_rev_cutoff(amount_cents: i64, start_date: &str, end_date: &str) -> JsonB {
    to_jsonb("wsn_rev_cutoff", rev_cutoff(amount_cents, start_date, end_date))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_mrr_waterfall(
    prev_mrr_json: &str,
    curr_mrr_json: &str,
    reactivated_ids_json: &str,
) -> JsonB {
    to_jsonb(
        "wsn_mrr_waterfall",
        mrr_waterfall(prev_mrr_json, curr_mrr_json, reactivated_ids_json),
    )
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_nrr_grr(
    beginning_mrr_cents: i64,
    expansion_mrr_cents: i64,
    contraction_mrr_cents: i64,
    churn_mrr_cents: i64,
) -> JsonB {
    to_jsonb(
        "wsn_nrr_grr",
        nrr_grr(
            beginning_mrr_cents,
            expansion_mrr_cents,
            contraction_mrr_cents,
            churn_mrr_cents,
        ),
    )
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_customer_ltv(
    arpa_monthly_cents: i64,
    gross_margin_bps: i32,
    monthly_churn_bps: i32,
    discount_rate_annual_bps: i32,
) -> JsonB {
    to_jsonb(
        "wsn_customer_ltv",
        customer_ltv(
            arpa_monthly_cents,
            gross_margin_bps,
            monthly_churn_bps,
            discount_rate_annual_bps,
        ),
    )
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_cac_payback(
    sales_marketing_cents: i64,
    new_customers: i64,
    arpa_monthly_cents: i64,
    gross_margin_bps: i32,
    monthly_churn_bps: i32,
) -> JsonB {
    to_jsonb(
        "wsn_cac_payback",
        cac_payback(
            sales_marketing_cents,
            new_customers,
            arpa_monthly_cents,
            gross_margin_bps,
            monthly_churn_bps,
        ),
    )
}

#[pg_extern(immutable, parallel_safe, strict)]
fn wsn_cohort_retention(cohort_mrr_json: &str) -> JsonB {
    to_jsonb("wsn_cohort_retention", cohort_retention(cohort_mrr_json))
}
