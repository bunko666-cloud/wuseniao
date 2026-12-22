use crate::error::{WsnError, WsnResult};
use crate::math::{round4, round_bps_i128, round_div_i128, to_i64};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

// ---------------------------------------------------------------------------
// 11. MRR / ARR Movement Waterfall (wsn_mrr_waterfall)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct CustomerMrrInput {
    pub customer_id: String,
    pub mrr_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct MrrWaterfallResult {
    pub beginning_mrr_cents: i64,
    pub new_mrr_cents: i64,
    pub reactivation_mrr_cents: i64,
    pub expansion_mrr_cents: i64,
    pub contraction_mrr_cents: i64,
    pub churn_mrr_cents: i64,
    pub net_new_mrr_cents: i64,
    pub ending_mrr_cents: i64,
    pub beginning_arr_cents: i64,
    pub ending_arr_cents: i64,
    pub net_new_arr_cents: i64,
    pub quick_ratio: Option<f64>,
    pub beginning_customers: usize,
    pub ending_customers: usize,
    pub new_customers: usize,
    pub reactivated_customers: usize,
    pub churned_customers: usize,
}

fn parse_mrr_map(json: &str, label: &str) -> WsnResult<BTreeMap<String, i64>> {
    let rows: Vec<CustomerMrrInput> = serde_json::from_str(json)
        .map_err(|e| WsnError::invalid(format!("invalid {label}: {e}")))?;
    let mut map = BTreeMap::new();
    for r in rows {
        if r.customer_id.trim().is_empty() {
            return Err(WsnError::invalid(format!("{label}: customer_id must not be empty")));
        }
        if r.mrr_cents < 0 {
            return Err(WsnError::invalid(format!("{label}: mrr_cents must be >= 0")));
        }
        if map.insert(r.customer_id, r.mrr_cents).is_some() {
            return Err(WsnError::invalid(format!("{label}: duplicate customer_id")));
        }
    }
    Ok(map)
}

pub fn mrr_waterfall(
    prev_mrr_json: &str,
    curr_mrr_json: &str,
    reactivated_ids_json: &str,
) -> WsnResult<MrrWaterfallResult> {
    let prev = parse_mrr_map(prev_mrr_json, "prev_mrr_json")?;
    let curr = parse_mrr_map(curr_mrr_json, "curr_mrr_json")?;
    let reactivated_vec: Vec<String> = serde_json::from_str(reactivated_ids_json)
        .map_err(|e| WsnError::invalid(format!("invalid reactivated_ids_json: {e}")))?;
    let reactivated: BTreeSet<String> = reactivated_vec.into_iter().collect();

    let mut all_ids: BTreeSet<String> = BTreeSet::new();
    for k in prev.keys() {
        all_ids.insert(k.clone());
    }
    for k in curr.keys() {
        all_ids.insert(k.clone());
    }

    let mut beg_mrr: i128 = 0;
    let mut end_mrr: i128 = 0;
    let mut new_mrr: i128 = 0;
    let mut react_mrr: i128 = 0;
    let mut exp_mrr: i128 = 0;
    let mut con_mrr: i128 = 0;
    let mut churn_mrr: i128 = 0;

    let mut beg_cust = 0usize;
    let mut end_cust = 0usize;
    let mut new_cust = 0usize;
    let mut react_cust = 0usize;
    let mut churn_cust = 0usize;

    for id in &all_ids {
        let p = *prev.get(id).unwrap_or(&0);
        let c = *curr.get(id).unwrap_or(&0);
        if p > 0 {
            beg_cust += 1;
            beg_mrr += p as i128;
        }
        if c > 0 {
            end_cust += 1;
            end_mrr += c as i128;
        }

        match (p > 0, c > 0) {
            (false, true) => {
                if reactivated.contains(id) {
                    react_mrr += c as i128;
                    react_cust += 1;
                } else {
                    new_mrr += c as i128;
                    new_cust += 1;
                }
            }
            (true, false) => {
                churn_mrr += p as i128;
                churn_cust += 1;
            }
            (true, true) => {
                if c > p {
                    exp_mrr += (c - p) as i128;
                } else if c < p {
                    con_mrr += (p - c) as i128;
                }
            }
            (false, false) => {}
        }
    }

    let net_new = new_mrr + react_mrr + exp_mrr - con_mrr - churn_mrr;
    let gross_loss = con_mrr + churn_mrr;
    let quick_ratio = if gross_loss > 0 {
        Some(round4(((new_mrr + react_mrr + exp_mrr) as f64) / (gross_loss as f64)))
    } else {
        None
    };

    Ok(MrrWaterfallResult {
        beginning_mrr_cents: to_i64(beg_mrr)?,
        new_mrr_cents: to_i64(new_mrr)?,
        reactivation_mrr_cents: to_i64(react_mrr)?,
        expansion_mrr_cents: to_i64(exp_mrr)?,
        contraction_mrr_cents: to_i64(con_mrr)?,
        churn_mrr_cents: to_i64(churn_mrr)?,
        net_new_mrr_cents: to_i64(net_new)?,
        ending_mrr_cents: to_i64(end_mrr)?,
        beginning_arr_cents: to_i64(beg_mrr * 12)?,
        ending_arr_cents: to_i64(end_mrr * 12)?,
        net_new_arr_cents: to_i64(net_new * 12)?,
        quick_ratio,
        beginning_customers: beg_cust,
        ending_customers: end_cust,
        new_customers: new_cust,
        reactivated_customers: react_cust,
        churned_customers: churn_cust,
    })
}

// ---------------------------------------------------------------------------
// 12. NRR and GRR (wsn_nrr_grr)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct NrrGrrResult {
    pub beginning_mrr_cents: i64,
    pub retained_base_mrr_cents: i64,
    pub net_retained_mrr_cents: i64,
    pub grr_pct: f64,
    pub nrr_pct: f64,
    pub expansion_rate_pct: f64,
    pub gross_churn_rate_pct: f64,
    pub net_dollar_churn_pct: f64,
    pub annualized_nrr_pct: f64,
}

pub fn nrr_grr(
    beginning_mrr_cents: i64,
    expansion_mrr_cents: i64,
    contraction_mrr_cents: i64,
    churn_mrr_cents: i64,
) -> WsnResult<NrrGrrResult> {
    if beginning_mrr_cents <= 0 {
        return Err(WsnError::invalid("beginning_mrr_cents must be > 0"));
    }
    if expansion_mrr_cents < 0 || contraction_mrr_cents < 0 || churn_mrr_cents < 0 {
        return Err(WsnError::invalid(
            "expansion, contraction, and churn MRR must be >= 0",
        ));
    }
    let beg = beginning_mrr_cents as i128;
    let exp = expansion_mrr_cents as i128;
    let con = contraction_mrr_cents as i128;
    let chu = churn_mrr_cents as i128;
    if con + chu > beg {
        return Err(WsnError::invalid(
            "contraction + churn cannot exceed beginning_mrr_cents",
        ));
    }

    let retained_base = beg - con - chu;
    let net_retained = beg + exp - con - chu;

    let grr_ratio = (retained_base as f64) / (beg as f64);
    let nrr_ratio = (net_retained as f64) / (beg as f64);
    let exp_pct = ((exp as f64) / (beg as f64)) * 100.0;
    let gross_churn_pct = (((con + chu) as f64) / (beg as f64)) * 100.0;
    let net_churn_pct = (((con + chu - exp) as f64) / (beg as f64)) * 100.0;
    let ann_nrr_pct = nrr_ratio.powi(12) * 100.0;

    Ok(NrrGrrResult {
        beginning_mrr_cents,
        retained_base_mrr_cents: to_i64(retained_base)?,
        net_retained_mrr_cents: to_i64(net_retained)?,
        grr_pct: round4(grr_ratio * 100.0),
        nrr_pct: round4(nrr_ratio * 100.0),
        expansion_rate_pct: round4(exp_pct),
        gross_churn_rate_pct: round4(gross_churn_pct),
        net_dollar_churn_pct: round4(net_churn_pct),
        annualized_nrr_pct: round4(ann_nrr_pct),
    })
}

// ---------------------------------------------------------------------------
// 13. Customer LTV (wsn_customer_ltv)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct CustomerLtvResult {
    pub arpa_monthly_cents: i64,
    pub gross_margin_bps: i32,
    pub monthly_churn_bps: i32,
    pub discount_rate_annual_bps: i32,
    pub monthly_gross_profit_cents: i64,
    pub expected_lifetime_months: f64,
    pub simple_ltv_cents: i64,
    pub discounted_ltv_cents: i64,
}

pub fn customer_ltv(
    arpa_monthly_cents: i64,
    gross_margin_bps: i32,
    monthly_churn_bps: i32,
    discount_rate_annual_bps: i32,
) -> WsnResult<CustomerLtvResult> {
    if arpa_monthly_cents <= 0 {
        return Err(WsnError::invalid("arpa_monthly_cents must be > 0"));
    }
    if !(1..=10_000).contains(&gross_margin_bps) {
        return Err(WsnError::invalid("gross_margin_bps must be in 1..=10000"));
    }
    if !(1..=10_000).contains(&monthly_churn_bps) {
        return Err(WsnError::invalid("monthly_churn_bps must be in 1..=10000"));
    }
    if !(0..=10_000).contains(&discount_rate_annual_bps) {
        return Err(WsnError::invalid(
            "discount_rate_annual_bps must be in 0..=10000",
        ));
    }

    let monthly_gp = round_bps_i128(arpa_monthly_cents as i128, gross_margin_bps as i128)?;
    let churn_rate = (monthly_churn_bps as f64) / 10_000.0;
    let lifetime_m = 1.0 / churn_rate;
    let simple_ltv = round_div_i128(monthly_gp * 10_000, monthly_churn_bps as i128)?;

    let r_annual = (discount_rate_annual_bps as f64) / 10_000.0;
    let r_monthly = if discount_rate_annual_bps == 0 {
        0.0
    } else {
        (1.0 + r_annual).powf(1.0 / 12.0) - 1.0
    };
    let dcf_ltv = if discount_rate_annual_bps == 0 {
        simple_ltv
    } else {
        ((monthly_gp as f64) / (churn_rate + r_monthly)).round() as i128
    };

    Ok(CustomerLtvResult {
        arpa_monthly_cents,
        gross_margin_bps,
        monthly_churn_bps,
        discount_rate_annual_bps,
        monthly_gross_profit_cents: to_i64(monthly_gp)?,
        expected_lifetime_months: round4(lifetime_m),
        simple_ltv_cents: to_i64(simple_ltv)?,
        discounted_ltv_cents: to_i64(dcf_ltv)?,
    })
}

// ---------------------------------------------------------------------------
// 14. CAC and CAC Payback (wsn_cac_payback)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct CacPaybackResult {
    pub sales_marketing_cents: i64,
    pub new_customers: i64,
    pub cac_cents: i64,
    pub monthly_gross_profit_cents: i64,
    pub payback_months: f64,
    pub simple_ltv_cents: i64,
    pub ltv_to_cac_ratio: Option<f64>,
    pub health_band: String,
}

pub fn cac_payback(
    sales_marketing_cents: i64,
    new_customers: i64,
    arpa_monthly_cents: i64,
    gross_margin_bps: i32,
    monthly_churn_bps: i32,
) -> WsnResult<CacPaybackResult> {
    if sales_marketing_cents < 0 {
        return Err(WsnError::invalid("sales_marketing_cents must be >= 0"));
    }
    if new_customers <= 0 {
        return Err(WsnError::invalid("new_customers must be > 0"));
    }
    if arpa_monthly_cents <= 0 {
        return Err(WsnError::invalid("arpa_monthly_cents must be > 0"));
    }
    if !(1..=10_000).contains(&gross_margin_bps) {
        return Err(WsnError::invalid("gross_margin_bps must be in 1..=10000"));
    }
    if !(1..=10_000).contains(&monthly_churn_bps) {
        return Err(WsnError::invalid("monthly_churn_bps must be in 1..=10000"));
    }

    let cac = round_div_i128(sales_marketing_cents as i128, new_customers as i128)?;
    let monthly_gp = round_bps_i128(arpa_monthly_cents as i128, gross_margin_bps as i128)?;
    if monthly_gp <= 0 {
        return Err(WsnError::invalid("monthly gross profit must be > 0"));
    }
    let payback = (cac as f64) / (monthly_gp as f64);
    let simple_ltv = round_div_i128(monthly_gp * 10_000, monthly_churn_bps as i128)?;
    let ratio = if cac > 0 {
        Some(round4((simple_ltv as f64) / (cac as f64)))
    } else {
        None
    };

    let band = match ratio {
        None => "ORGANIC".to_string(),
        Some(r) if payback <= 12.0 && r >= 5.0 => "ELITE".to_string(),
        Some(r) if payback <= 18.0 && r >= 3.0 => "HEALTHY".to_string(),
        Some(r) if payback <= 24.0 && r >= 2.0 => "WATCH".to_string(),
        _ => "AT_RISK".to_string(),
    };

    Ok(CacPaybackResult {
        sales_marketing_cents,
        new_customers,
        cac_cents: to_i64(cac)?,
        monthly_gross_profit_cents: to_i64(monthly_gp)?,
        payback_months: round4(payback),
        simple_ltv_cents: to_i64(simple_ltv)?,
        ltv_to_cac_ratio: ratio,
        health_band: band,
    })
}

// ---------------------------------------------------------------------------
// 15. Churn and Retention Cohort Metrics (wsn_cohort_retention)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct CohortPointInput {
    pub period: i32,
    pub customers: i64,
    pub mrr_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct CohortPointMetrics {
    pub period: i32,
    pub customers: i64,
    pub mrr_cents: i64,
    pub logo_retention_pct: f64,
    pub revenue_retention_pct: f64,
    pub period_logo_churn_pct: f64,
    pub period_mrr_churn_pct: f64,
}

#[derive(Debug, Serialize)]
pub struct CohortRetentionResult {
    pub initial_customers: i64,
    pub initial_mrr_cents: i64,
    pub observed_periods: usize,
    pub final_logo_retention_pct: f64,
    pub final_revenue_retention_pct: f64,
    pub avg_period_logo_churn_pct: f64,
    pub avg_period_mrr_churn_pct: f64,
    pub cumulative_revenue_cents: i64,
    pub implied_lifetime_periods: Option<f64>,
    pub curve: Vec<CohortPointMetrics>,
}

pub fn cohort_retention(cohort_mrr_json: &str) -> WsnResult<CohortRetentionResult> {
    let mut pts: Vec<CohortPointInput> = serde_json::from_str(cohort_mrr_json)
        .map_err(|e| WsnError::invalid(format!("invalid cohort_mrr_json: {e}")))?;
    if pts.len() < 2 {
        return Err(WsnError::invalid(
            "cohort_mrr_json must contain at least 2 periods",
        ));
    }
    pts.sort_by_key(|p| p.period);
    for i in 1..pts.len() {
        if pts[i].period <= pts[i - 1].period {
            return Err(WsnError::invalid("cohort periods must be strictly increasing"));
        }
    }
    if pts[0].customers <= 0 || pts[0].mrr_cents <= 0 {
        return Err(WsnError::invalid(
            "initial cohort period must have customers > 0 and mrr_cents > 0",
        ));
    }
    for p in &pts {
        if p.customers < 0 || p.mrr_cents < 0 {
            return Err(WsnError::invalid("cohort customers and mrr_cents must be >= 0"));
        }
    }

    let init_c = pts[0].customers;
    let init_mrr = pts[0].mrr_cents;

    let mut curve = Vec::with_capacity(pts.len());
    let mut cum_rev: i128 = 0;
    let mut sum_logo_churn = 0.0_f64;
    let mut sum_mrr_churn = 0.0_f64;
    let mut step_cnt = 0usize;

    for i in 0..pts.len() {
        let p = &pts[i];
        cum_rev += p.mrr_cents as i128;
        let logo_ret = ((p.customers as f64) / (init_c as f64)) * 100.0;
        let rev_ret = ((p.mrr_cents as f64) / (init_mrr as f64)) * 100.0;

        let (p_logo_churn, p_mrr_churn) = if i == 0 {
            (0.0, 0.0)
        } else {
            let prev = &pts[i - 1];
            let lc = if prev.customers > 0 {
                (((prev.customers - p.customers) as f64) / (prev.customers as f64)) * 100.0
            } else {
                0.0
            };
            let mc = if prev.mrr_cents > 0 {
                (((prev.mrr_cents - p.mrr_cents) as f64) / (prev.mrr_cents as f64)) * 100.0
            } else {
                0.0
            };
            sum_logo_churn += lc;
            sum_mrr_churn += mc;
            step_cnt += 1;
            (lc, mc)
        };

        curve.push(CohortPointMetrics {
            period: p.period,
            customers: p.customers,
            mrr_cents: p.mrr_cents,
            logo_retention_pct: round4(logo_ret),
            revenue_retention_pct: round4(rev_ret),
            period_logo_churn_pct: round4(p_logo_churn),
            period_mrr_churn_pct: round4(p_mrr_churn),
        });
    }

    let avg_lc = sum_logo_churn / (step_cnt as f64);
    let avg_mc = sum_mrr_churn / (step_cnt as f64);
    let implied_life = if avg_lc > 0.0 {
        Some(round4(100.0 / avg_lc))
    } else {
        None
    };

    let last = curve.last().unwrap();
    Ok(CohortRetentionResult {
        initial_customers: init_c,
        initial_mrr_cents: init_mrr,
        observed_periods: pts.len(),
        final_logo_retention_pct: last.logo_retention_pct,
        final_revenue_retention_pct: last.revenue_retention_pct,
        avg_period_logo_churn_pct: round4(avg_lc),
        avg_period_mrr_churn_pct: round4(avg_mc),
        cumulative_revenue_cents: to_i64(cum_rev)?,
        implied_lifetime_periods: implied_life,
        curve,
    })
}
