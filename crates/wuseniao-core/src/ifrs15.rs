use crate::error::{WsnError, WsnResult};
use crate::math::{
    allocate_cents_i128, check_finite, round4, round6, round_bps_i128, round_div_i128, to_i64,
};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// 4. IFRS 15 Five-Step Contract Assessment (wsn_ifrs15_assess)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct Ifrs15ObligationSummaryInput {
    pub id: String,
    pub distinct: bool,
    pub pattern: String, // "over_time" | "point_in_time"
    pub ssp_cents: i64,
}

#[derive(Debug, Deserialize)]
pub struct Ifrs15ContractInput {
    pub contract_id: String,
    pub approved: bool,
    pub rights_identifiable: bool,
    pub payment_terms_identifiable: bool,
    pub commercial_substance: bool,
    pub collectibility_probable: bool,
    pub fixed_consideration_cents: i64,
    #[serde(default)]
    pub variable_constrained_cents: i64,
    #[serde(default)]
    pub payable_to_customer_cents: i64,
    #[serde(default)]
    pub financing_component_cents: i64,
    pub obligations: Vec<Ifrs15ObligationSummaryInput>,
}

#[derive(Debug, Serialize)]
pub struct Ifrs15AssessResult {
    pub contract_id: String,
    pub step1_contract_valid: bool,
    pub step1_failed_criteria: Vec<String>,
    pub step2_total_obligations: usize,
    pub step2_distinct_obligations: usize,
    pub step2_bundled_obligations: usize,
    pub step3_transaction_price_cents: i64,
    pub step4_total_ssp_cents: i64,
    pub step4_discount_cents: i64,
    pub step4_discount_bps: i64,
    pub step5_over_time_count: usize,
    pub step5_point_in_time_count: usize,
    pub assessment_status: String,
}

pub fn ifrs15_assess(contract_json: &str) -> WsnResult<Ifrs15AssessResult> {
    let c: Ifrs15ContractInput = serde_json::from_str(contract_json)
        .map_err(|e| WsnError::invalid(format!("invalid contract_json: {e}")))?;
    if c.contract_id.trim().is_empty() {
        return Err(WsnError::invalid("contract_id must not be empty"));
    }
    if c.obligations.is_empty() {
        return Err(WsnError::invalid("obligations must not be empty"));
    }
    if c.fixed_consideration_cents < 0 || c.payable_to_customer_cents < 0 {
        return Err(WsnError::invalid(
            "fixed_consideration_cents and payable_to_customer_cents must be >= 0",
        ));
    }

    let mut failed = Vec::new();
    if !c.approved {
        failed.push("approved".to_string());
    }
    if !c.rights_identifiable {
        failed.push("rights_identifiable".to_string());
    }
    if !c.payment_terms_identifiable {
        failed.push("payment_terms_identifiable".to_string());
    }
    if !c.commercial_substance {
        failed.push("commercial_substance".to_string());
    }
    if !c.collectibility_probable {
        failed.push("collectibility_probable".to_string());
    }
    let step1_valid = failed.is_empty();

    let mut distinct_cnt = 0usize;
    let mut bundled_cnt = 0usize;
    let mut over_time_cnt = 0usize;
    let mut pit_cnt = 0usize;
    let mut total_ssp: i128 = 0;

    for ob in &c.obligations {
        if ob.id.trim().is_empty() {
            return Err(WsnError::invalid("obligation id must not be empty"));
        }
        if ob.ssp_cents <= 0 {
            return Err(WsnError::invalid("obligation ssp_cents must be > 0"));
        }
        if ob.distinct {
            distinct_cnt += 1;
        } else {
            bundled_cnt += 1;
        }
        match ob.pattern.as_str() {
            "over_time" => over_time_cnt += 1,
            "point_in_time" => pit_cnt += 1,
            _ => {
                return Err(WsnError::invalid(
                    "obligation pattern must be 'over_time' or 'point_in_time'",
                ));
            }
        }
        total_ssp = total_ssp
            .checked_add(ob.ssp_cents as i128)
            .ok_or_else(|| WsnError::invalid("overflow in total_ssp_cents"))?;
    }

    let tx_price: i128 = (c.fixed_consideration_cents as i128)
        + (c.variable_constrained_cents as i128)
        - (c.payable_to_customer_cents as i128)
        + (c.financing_component_cents as i128);
    if tx_price < 0 {
        return Err(WsnError::invalid("computed transaction price must be >= 0"));
    }

    let discount = total_ssp - tx_price;
    let discount_bps = round_div_i128(discount * 10_000, total_ssp)?;
    let status = if step1_valid {
        "QUALIFIED_FOR_RECOGNITION".to_string()
    } else {
        "DEFER_PENDING_IFRS15_9_CRITERIA".to_string()
    };

    Ok(Ifrs15AssessResult {
        contract_id: c.contract_id,
        step1_contract_valid: step1_valid,
        step1_failed_criteria: failed,
        step2_total_obligations: c.obligations.len(),
        step2_distinct_obligations: distinct_cnt,
        step2_bundled_obligations: bundled_cnt,
        step3_transaction_price_cents: to_i64(tx_price)?,
        step4_total_ssp_cents: to_i64(total_ssp)?,
        step4_discount_cents: to_i64(discount)?,
        step4_discount_bps: to_i64(discount_bps)?,
        step5_over_time_count: over_time_cnt,
        step5_point_in_time_count: pit_cnt,
        assessment_status: status,
    })
}

// ---------------------------------------------------------------------------
// 5. SSP Allocation across Performance Obligations (wsn_ssp_allocate)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct SspObligationInput {
    pub id: String,
    pub ssp_cents: i64,
    #[serde(default = "default_ssp_method")]
    pub ssp_method: String,
    #[serde(default = "default_pattern")]
    pub pattern: String,
}

fn default_ssp_method() -> String {
    "observable".to_string()
}

fn default_pattern() -> String {
    "over_time".to_string()
}

#[derive(Debug, Serialize)]
pub struct SspObligationAlloc {
    pub id: String,
    pub ssp_cents: i64,
    pub ssp_method: String,
    pub pattern: String,
    pub weight_pct: f64,
    pub allocated_cents: i64,
    pub discount_allocated_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct SspAllocateResult {
    pub transaction_price_cents: i64,
    pub total_ssp_cents: i64,
    pub total_discount_cents: i64,
    pub discount_bps: i64,
    pub allocations: Vec<SspObligationAlloc>,
}

pub fn ssp_allocate(
    transaction_price_cents: i64,
    obligations_json: &str,
) -> WsnResult<SspAllocateResult> {
    if transaction_price_cents < 0 {
        return Err(WsnError::invalid("transaction_price_cents must be >= 0"));
    }
    let obs: Vec<SspObligationInput> = serde_json::from_str(obligations_json)
        .map_err(|e| WsnError::invalid(format!("invalid obligations_json: {e}")))?;
    if obs.is_empty() {
        return Err(WsnError::invalid("obligations_json must not be empty"));
    }

    let mut weights: Vec<i128> = Vec::with_capacity(obs.len());
    let mut total_ssp: i128 = 0;

    for ob in &obs {
        if ob.id.trim().is_empty() {
            return Err(WsnError::invalid("obligation id must not be empty"));
        }
        if ob.ssp_cents <= 0 {
            return Err(WsnError::invalid("obligation ssp_cents must be > 0"));
        }
        if !matches!(
            ob.ssp_method.as_str(),
            "observable" | "adjusted_market" | "cost_plus" | "residual"
        ) {
            return Err(WsnError::invalid(
                "ssp_method must be 'observable', 'adjusted_market', 'cost_plus', or 'residual'",
            ));
        }
        if !matches!(ob.pattern.as_str(), "over_time" | "point_in_time") {
            return Err(WsnError::invalid(
                "pattern must be 'over_time' or 'point_in_time'",
            ));
        }
        let w = ob.ssp_cents as i128;
        total_ssp = total_ssp
            .checked_add(w)
            .ok_or_else(|| WsnError::invalid("overflow in total_ssp_cents"))?;
        weights.push(w);
    }

    let allocs = allocate_cents_i128(transaction_price_cents as i128, &weights)?;
    let total_disc = total_ssp - (transaction_price_cents as i128);
    let disc_bps = round_div_i128(total_disc * 10_000, total_ssp)?;

    let mut out = Vec::with_capacity(obs.len());
    for ((ob, &w), &al) in obs.iter().zip(weights.iter()).zip(allocs.iter()) {
        out.push(SspObligationAlloc {
            id: ob.id.clone(),
            ssp_cents: ob.ssp_cents,
            ssp_method: ob.ssp_method.clone(),
            pattern: ob.pattern.clone(),
            weight_pct: round4(((w as f64) / (total_ssp as f64)) * 100.0),
            allocated_cents: to_i64(al)?,
            discount_allocated_cents: to_i64(w - al)?,
        });
    }

    Ok(SspAllocateResult {
        transaction_price_cents,
        total_ssp_cents: to_i64(total_ssp)?,
        total_discount_cents: to_i64(total_disc)?,
        discount_bps: to_i64(disc_bps)?,
        allocations: out,
    })
}

// ---------------------------------------------------------------------------
// 6. Deferred Revenue & Recognition Schedule (wsn_rev_schedule)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct RevScheduleRow {
    pub period: i32,
    pub opening_deferred_cents: i64,
    pub recognized_cents: i64,
    pub cumulative_recognized_cents: i64,
    pub ending_deferred_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct RevScheduleResult {
    pub allocated_cents: i64,
    pub periods: i32,
    pub pattern: String,
    pub total_recognized_cents: i64,
    pub schedule: Vec<RevScheduleRow>,
}

pub fn rev_schedule(
    allocated_cents: i64,
    periods: i32,
    pattern: &str,
    recognition_period: i32,
    weights_json: &str,
) -> WsnResult<RevScheduleResult> {
    if allocated_cents < 0 {
        return Err(WsnError::invalid("allocated_cents must be >= 0"));
    }
    if !(1..=600).contains(&periods) {
        return Err(WsnError::invalid("periods must be between 1 and 600"));
    }

    let pat = pattern.trim().to_ascii_lowercase();
    let p_usize = periods as usize;
    let per_period_cents: Vec<i128> = match pat.as_str() {
        "straight_line" => {
            let weights = vec![1_i128; p_usize];
            allocate_cents_i128(allocated_cents as i128, &weights)?
        }
        "point_in_time" => {
            if !(1..=periods).contains(&recognition_period) {
                return Err(WsnError::invalid(
                    "recognition_period must be between 1 and periods for point_in_time",
                ));
            }
            let mut v = vec![0_i128; p_usize];
            v[(recognition_period - 1) as usize] = allocated_cents as i128;
            v
        }
        "usage_weighted" | "cost_to_cost" => {
            let raw_w: Vec<f64> = serde_json::from_str(weights_json)
                .map_err(|e| WsnError::invalid(format!("invalid weights_json: {e}")))?;
            if raw_w.len() != p_usize {
                return Err(WsnError::invalid(
                    "weights_json length must equal periods",
                ));
            }
            let mut scaled = Vec::with_capacity(p_usize);
            for &w in &raw_w {
                check_finite(w, "weight")?;
                if w < 0.0 {
                    return Err(WsnError::invalid("schedule weight must be >= 0"));
                }
                scaled.push((w * 1_000_000.0).round() as i128);
            }
            allocate_cents_i128(allocated_cents as i128, &scaled)?
        }
        _ => {
            return Err(WsnError::invalid(
                "pattern must be 'straight_line', 'point_in_time', 'usage_weighted', or 'cost_to_cost'",
            ));
        }
    };

    let mut schedule = Vec::with_capacity(p_usize);
    let mut deferred = allocated_cents as i128;
    let mut cum_rec: i128 = 0;

    for (idx, &rec) in per_period_cents.iter().enumerate() {
        let opening = deferred;
        cum_rec += rec;
        deferred -= rec;
        schedule.push(RevScheduleRow {
            period: (idx + 1) as i32,
            opening_deferred_cents: to_i64(opening)?,
            recognized_cents: to_i64(rec)?,
            cumulative_recognized_cents: to_i64(cum_rec)?,
            ending_deferred_cents: to_i64(deferred)?,
        });
    }

    Ok(RevScheduleResult {
        allocated_cents,
        periods,
        pattern: pat,
        total_recognized_cents: to_i64(cum_rec)?,
        schedule,
    })
}

// ---------------------------------------------------------------------------
// 7. Contract Asset / Contract Liability Rollforward (wsn_contract_balance)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct ContractBalanceResult {
    pub opening_net_position_cents: i64,
    pub recognized_rev_cents: i64,
    pub billed_cents: i64,
    pub cash_collected_cents: i64,
    pub closing_contract_asset_cents: i64,
    pub closing_contract_liability_cents: i64,
    pub closing_net_position_cents: i64,
    pub ar_net_change_cents: i64,
    pub opening_liability_satisfied_cents: i64,
    pub position_label: String,
}

pub fn contract_balance(
    opening_asset_cents: i64,
    opening_liability_cents: i64,
    recognized_rev_cents: i64,
    billed_cents: i64,
    cash_collected_cents: i64,
) -> WsnResult<ContractBalanceResult> {
    if opening_asset_cents < 0
        || opening_liability_cents < 0
        || recognized_rev_cents < 0
        || billed_cents < 0
        || cash_collected_cents < 0
    {
        return Err(WsnError::invalid(
            "all contract balance inputs must be non-negative",
        ));
    }
    if opening_asset_cents > 0 && opening_liability_cents > 0 {
        return Err(WsnError::invalid(
            "IFRS 15 presents a single contract net: opening_asset_cents and opening_liability_cents cannot both be > 0",
        ));
    }

    let open_net = (opening_asset_cents as i128) - (opening_liability_cents as i128);
    let close_net = open_net + (recognized_rev_cents as i128) - (billed_cents as i128);
    let (close_asset, close_liab, label) = if close_net > 0 {
        (close_net, 0_i128, "CONTRACT_ASSET".to_string())
    } else if close_net < 0 {
        (0_i128, -close_net, "CONTRACT_LIABILITY".to_string())
    } else {
        (0_i128, 0_i128, "BALANCED".to_string())
    };

    let open_liab_satisfied = (opening_liability_cents as i128).min(recognized_rev_cents as i128);
    let ar_change = (billed_cents as i128) - (cash_collected_cents as i128);

    Ok(ContractBalanceResult {
        opening_net_position_cents: to_i64(open_net)?,
        recognized_rev_cents,
        billed_cents,
        cash_collected_cents,
        closing_contract_asset_cents: to_i64(close_asset)?,
        closing_contract_liability_cents: to_i64(close_liab)?,
        closing_net_position_cents: to_i64(close_net)?,
        ar_net_change_cents: to_i64(ar_change)?,
        opening_liability_satisfied_cents: to_i64(open_liab_satisfied)?,
        position_label: label,
    })
}

// ---------------------------------------------------------------------------
// 8. Variable Consideration Estimate with Constraint (wsn_var_consideration)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct VarScenarioInput {
    pub amount_cents: i64,
    pub prob_bps: i32,
}

#[derive(Debug, Serialize)]
pub struct VarConsiderationResult {
    pub method: String,
    pub unconstrained_cents: i64,
    pub constrained_cap_cents: i64,
    pub recognized_estimate_cents: i64,
    pub constraint_haircut_cents: i64,
    pub constraint_prob_bps: i32,
    pub reversal_risk_capped: bool,
}

pub fn var_consideration(
    scenarios_json: &str,
    method: &str,
    constraint_prob_bps: i32,
) -> WsnResult<VarConsiderationResult> {
    if !(1..=10_000).contains(&constraint_prob_bps) {
        return Err(WsnError::invalid(
            "constraint_prob_bps must be in 1..=10000",
        ));
    }
    let m = method.trim().to_ascii_lowercase();
    if m != "expected_value" && m != "most_likely" {
        return Err(WsnError::invalid(
            "method must be 'expected_value' or 'most_likely'",
        ));
    }

    let mut scenarios: Vec<VarScenarioInput> = serde_json::from_str(scenarios_json)
        .map_err(|e| WsnError::invalid(format!("invalid scenarios_json: {e}")))?;
    if scenarios.is_empty() {
        return Err(WsnError::invalid("scenarios_json must not be empty"));
    }

    let mut prob_sum: i64 = 0;
    for s in &scenarios {
        if s.prob_bps <= 0 {
            return Err(WsnError::invalid("each scenario prob_bps must be > 0"));
        }
        prob_sum += s.prob_bps as i64;
    }
    if prob_sum != 10_000 {
        return Err(WsnError::invalid(format!(
            "scenario probabilities must sum to 10000 bps, got {prob_sum}"
        )));
    }

    let unconstrained: i128 = if m == "expected_value" {
        let mut weighted: i128 = 0;
        for s in &scenarios {
            weighted = weighted
                .checked_add((s.amount_cents as i128) * (s.prob_bps as i128))
                .ok_or_else(|| WsnError::invalid("overflow in expected value"))?;
        }
        round_div_i128(weighted, 10_000)?
    } else {
        // Most likely amount; tie-break by lower amount (conservative under IFRS 15)
        let best = scenarios
            .iter()
            .max_by(|a, b| a.prob_bps.cmp(&b.prob_bps).then_with(|| b.amount_cents.cmp(&a.amount_cents)))
            .unwrap();
        best.amount_cents as i128
    };

    // IFRS 15.56 constraint: highest amount A such that P(outcome >= A) >= constraint_prob_bps
    scenarios.sort_by(|a, b| b.amount_cents.cmp(&a.amount_cents));
    let mut cum_prob: i32 = 0;
    let mut cap = scenarios.last().unwrap().amount_cents as i128;
    for s in &scenarios {
        cum_prob += s.prob_bps;
        if cum_prob >= constraint_prob_bps {
            cap = s.amount_cents as i128;
            break;
        }
    }

    let recognized = unconstrained.min(cap);
    let haircut = unconstrained - recognized;

    Ok(VarConsiderationResult {
        method: m,
        unconstrained_cents: to_i64(unconstrained)?,
        constrained_cap_cents: to_i64(cap)?,
        recognized_estimate_cents: to_i64(recognized)?,
        constraint_haircut_cents: to_i64(haircut)?,
        constraint_prob_bps,
        reversal_risk_capped: haircut > 0,
    })
}

// ---------------------------------------------------------------------------
// 9. Discount / Rebate True-Up against Recognized Revenue (wsn_rebate_trueup)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct RebateTierInput {
    pub min_volume_cents: i64,
    pub rebate_bps: i32,
}

#[derive(Debug, Serialize)]
pub struct RebateTrueupResult {
    pub ytd_billed_cents: i64,
    pub ytd_recognized_cents: i64,
    pub applicable_rebate_bps: i32,
    pub target_rebate_accrual_cents: i64,
    pub prior_rebate_accrual_cents: i64,
    pub trueup_adjustment_cents: i64,
    pub adjusted_ytd_revenue_cents: i64,
    pub refund_liability_cents: i64,
}

pub fn rebate_trueup(
    ytd_billed_cents: i64,
    ytd_recognized_cents: i64,
    prior_rebate_accrual_cents: i64,
    rebate_tiers_json: &str,
) -> WsnResult<RebateTrueupResult> {
    if ytd_billed_cents < 0 || ytd_recognized_cents < 0 || prior_rebate_accrual_cents < 0 {
        return Err(WsnError::invalid(
            "ytd_billed_cents, ytd_recognized_cents, and prior_rebate_accrual_cents must be >= 0",
        ));
    }
    let mut tiers: Vec<RebateTierInput> = serde_json::from_str(rebate_tiers_json)
        .map_err(|e| WsnError::invalid(format!("invalid rebate_tiers_json: {e}")))?;
    if tiers.is_empty() {
        return Err(WsnError::invalid("rebate_tiers_json must not be empty"));
    }
    for t in &tiers {
        if t.min_volume_cents < 0 || !(0..=10_000).contains(&t.rebate_bps) {
            return Err(WsnError::invalid(
                "rebate tier min_volume_cents must be >= 0 and rebate_bps in 0..=10000",
            ));
        }
    }
    tiers.sort_by_key(|t| t.min_volume_cents);

    let mut applicable_bps: i32 = 0;
    for t in &tiers {
        if ytd_billed_cents >= t.min_volume_cents {
            applicable_bps = t.rebate_bps;
        }
    }

    let target = round_bps_i128(ytd_billed_cents as i128, applicable_bps as i128)?;
    let trueup = target - (prior_rebate_accrual_cents as i128);
    let adj_rev = (ytd_recognized_cents as i128) - trueup;

    Ok(RebateTrueupResult {
        ytd_billed_cents,
        ytd_recognized_cents,
        applicable_rebate_bps: applicable_bps,
        target_rebate_accrual_cents: to_i64(target)?,
        prior_rebate_accrual_cents,
        trueup_adjustment_cents: to_i64(trueup)?,
        adjusted_ytd_revenue_cents: to_i64(adj_rev)?,
        refund_liability_cents: to_i64(target)?,
    })
}

// ---------------------------------------------------------------------------
// 10. Revenue Cutoff / Period Allocation across Months (wsn_rev_cutoff)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct CutoffMonthAlloc {
    pub month: String,
    pub days: i32,
    pub day_share_pct: f64,
    pub allocated_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct RevCutoffResult {
    pub amount_cents: i64,
    pub start_date: String,
    pub end_date: String,
    pub total_days: i64,
    pub month_count: usize,
    pub months: Vec<CutoffMonthAlloc>,
}

fn is_leap_year(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)
}

fn days_in_month(y: i32, m: u32) -> i32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn parse_iso_date(s: &str) -> WsnResult<(i32, u32, i32)> {
    let parts: Vec<&str> = s.trim().split('-').collect();
    if parts.len() != 3 {
        return Err(WsnError::invalid(format!(
            "invalid ISO date '{s}', expected YYYY-MM-DD"
        )));
    }
    let y: i32 = parts[0]
        .parse()
        .map_err(|_| WsnError::invalid(format!("invalid year in '{s}'")))?;
    let m: u32 = parts[1]
        .parse()
        .map_err(|_| WsnError::invalid(format!("invalid month in '{s}'")))?;
    let d: i32 = parts[2]
        .parse()
        .map_err(|_| WsnError::invalid(format!("invalid day in '{s}'")))?;
    if !(1900..=2200).contains(&y) || !(1..=12).contains(&m) {
        return Err(WsnError::invalid(format!("date out of supported range: '{s}'")));
    }
    let dim = days_in_month(y, m);
    if d < 1 || d > dim {
        return Err(WsnError::invalid(format!("invalid calendar day in '{s}'")));
    }
    Ok((y, m, d))
}

pub fn rev_cutoff(
    amount_cents: i64,
    start_date: &str,
    end_date: &str,
) -> WsnResult<RevCutoffResult> {
    if amount_cents < 0 {
        return Err(WsnError::invalid("amount_cents must be >= 0"));
    }
    let (sy, sm, sd) = parse_iso_date(start_date)?;
    let (ey, em, ed) = parse_iso_date(end_date)?;
    if (sy, sm, sd) > (ey, em, ed) {
        return Err(WsnError::invalid("start_date must be <= end_date"));
    }

    let mut month_labels: Vec<String> = Vec::new();
    let mut month_days: Vec<i128> = Vec::new();
    let mut y = sy;
    let mut m = sm;

    loop {
        if month_labels.len() >= 1200 {
            return Err(WsnError::invalid("date span exceeds 1200 months"));
        }
        let dim = days_in_month(y, m);
        let first_day = if y == sy && m == sm { sd } else { 1 };
        let last_day = if y == ey && m == em { ed } else { dim };
        let d_cnt = (last_day - first_day + 1) as i128;

        month_labels.push(format!("{y:04}-{m:02}"));
        month_days.push(d_cnt);

        if y == ey && m == em {
            break;
        }
        if m == 12 {
            y += 1;
            m = 1;
        } else {
            m += 1;
        }
    }

    let total_days: i128 = month_days.iter().sum();
    let allocs = allocate_cents_i128(amount_cents as i128, &month_days)?;

    let mut months = Vec::with_capacity(month_labels.len());
    for ((lbl, &d), &al) in month_labels
        .into_iter()
        .zip(month_days.iter())
        .zip(allocs.iter())
    {
        months.push(CutoffMonthAlloc {
            month: lbl,
            days: d as i32,
            day_share_pct: round6(((d as f64) / (total_days as f64)) * 100.0),
            allocated_cents: to_i64(al)?,
        });
    }

    Ok(RevCutoffResult {
        amount_cents,
        start_date: format!("{sy:04}-{sm:02}-{sd:02}"),
        end_date: format!("{ey:04}-{em:02}-{ed:02}"),
        total_days: total_days as i64,
        month_count: months.len(),
        months,
    })
}
