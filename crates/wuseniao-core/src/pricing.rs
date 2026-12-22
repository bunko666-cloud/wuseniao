use crate::error::{WsnError, WsnResult};
use crate::math::{allocate_cents_i128, round4, round_bps_i128, round_div_i128, to_i64};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// 1. Multi-tier / volume pricing (wsn_tier_price)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct PriceTierInput {
    pub min_qty: i64,
    pub max_qty: Option<i64>,
    pub unit_price_cents: i64,
    #[serde(default)]
    pub flat_fee_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct TierSlice {
    pub tier_index: usize,
    pub min_qty: i64,
    pub max_qty: Option<i64>,
    pub units: i64,
    pub unit_price_cents: i64,
    pub flat_fee_cents: i64,
    pub subtotal_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct TierPriceResult {
    pub mode: String,
    pub quantity: i64,
    pub total_cents: i64,
    pub effective_unit_price_cents: f64,
    pub marginal_unit_price_cents: i64,
    pub breakdown: Vec<TierSlice>,
}

pub fn tier_price(quantity: i64, tiers_json: &str, mode: &str) -> WsnResult<TierPriceResult> {
    if quantity <= 0 {
        return Err(WsnError::invalid("quantity must be > 0"));
    }
    let mode_norm = mode.trim().to_ascii_lowercase();
    if mode_norm != "graduated" && mode_norm != "volume" && mode_norm != "stairstep" {
        return Err(WsnError::invalid(
            "mode must be 'graduated', 'volume', or 'stairstep'",
        ));
    }

    let mut tiers: Vec<PriceTierInput> = serde_json::from_str(tiers_json)
        .map_err(|e| WsnError::invalid(format!("invalid tiers_json: {e}")))?;
    if tiers.is_empty() {
        return Err(WsnError::invalid("tiers_json must contain at least one tier"));
    }

    tiers.sort_by_key(|t| t.min_qty);

    for (i, t) in tiers.iter().enumerate() {
        if t.min_qty <= 0 {
            return Err(WsnError::invalid("tier min_qty must be >= 1"));
        }
        if t.unit_price_cents < 0 || t.flat_fee_cents < 0 {
            return Err(WsnError::invalid("tier prices and flat_fee_cents must be >= 0"));
        }
        if let Some(mx) = t.max_qty {
            if mx < t.min_qty {
                return Err(WsnError::invalid("tier max_qty must be >= min_qty"));
            }
        }
        if i > 0 {
            let prev = &tiers[i - 1];
            match prev.max_qty {
                None => {
                    return Err(WsnError::invalid(
                        "unbounded tier (max_qty = null) must be the last tier",
                    ));
                }
                Some(prev_max) => {
                    if t.min_qty != prev_max + 1 {
                        return Err(WsnError::invalid(
                            "tiers must be contiguous without gaps or overlaps (min_qty = prev.max_qty + 1)",
                        ));
                    }
                }
            }
        } else if t.min_qty != 1 {
            return Err(WsnError::invalid("first tier must start at min_qty = 1"));
        }
    }

    let mut breakdown = Vec::new();
    let mut total: i128 = 0;
    let mut marginal_unit: i64 = 0;

    match mode_norm.as_str() {
        "graduated" => {
            let mut covered: i64 = 0;
            for (idx, t) in tiers.iter().enumerate() {
                if quantity < t.min_qty {
                    break;
                }
                let upper = match t.max_qty {
                    Some(mx) => quantity.min(mx),
                    None => quantity,
                };
                let units = upper - t.min_qty + 1;
                if units <= 0 {
                    continue;
                }
                let sub = (units as i128)
                    .checked_mul(t.unit_price_cents as i128)
                    .and_then(|v| v.checked_add(t.flat_fee_cents as i128))
                    .ok_or_else(|| WsnError::invalid("overflow computing tier subtotal"))?;
                total = total
                    .checked_add(sub)
                    .ok_or_else(|| WsnError::invalid("overflow computing total price"))?;
                marginal_unit = t.unit_price_cents;
                covered = upper;
                breakdown.push(TierSlice {
                    tier_index: idx + 1,
                    min_qty: t.min_qty,
                    max_qty: t.max_qty,
                    units,
                    unit_price_cents: t.unit_price_cents,
                    flat_fee_cents: t.flat_fee_cents,
                    subtotal_cents: to_i64(sub)?,
                });
            }
            if covered < quantity {
                return Err(WsnError::invalid(
                    "quantity exceeds highest configured tier max_qty",
                ));
            }
        }
        "volume" | "stairstep" => {
            let matched = tiers.iter().enumerate().find(|(_, t)| {
                quantity >= t.min_qty && t.max_qty.map_or(true, |mx| quantity <= mx)
            });
            let (idx, t) = matched.ok_or_else(|| {
                WsnError::invalid("quantity does not fall into any configured tier")
            })?;
            let sub = if mode_norm == "volume" {
                (quantity as i128)
                    .checked_mul(t.unit_price_cents as i128)
                    .and_then(|v| v.checked_add(t.flat_fee_cents as i128))
                    .ok_or_else(|| WsnError::invalid("overflow computing volume price"))?
            } else {
                t.flat_fee_cents as i128
            };
            total = sub;
            marginal_unit = if mode_norm == "volume" {
                t.unit_price_cents
            } else {
                0
            };
            breakdown.push(TierSlice {
                tier_index: idx + 1,
                min_qty: t.min_qty,
                max_qty: t.max_qty,
                units: quantity,
                unit_price_cents: t.unit_price_cents,
                flat_fee_cents: t.flat_fee_cents,
                subtotal_cents: to_i64(sub)?,
            });
        }
        _ => unreachable!(),
    }

    let total_i64 = to_i64(total)?;
    let eff = round4((total as f64) / (quantity as f64));
    Ok(TierPriceResult {
        mode: mode_norm,
        quantity,
        total_cents: total_i64,
        effective_unit_price_cents: eff,
        marginal_unit_price_cents: marginal_unit,
        breakdown,
    })
}

// ---------------------------------------------------------------------------
// 2. Bundle and package price allocation (wsn_bundle_allocate)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct BundleItemInput {
    pub sku: String,
    pub qty: i64,
    pub list_unit_price_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct BundleItemAlloc {
    pub sku: String,
    pub qty: i64,
    pub list_total_cents: i64,
    pub weight_bps: i64,
    pub allocated_cents: i64,
    pub allocated_unit_cents: f64,
    pub discount_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct BundleAllocateResult {
    pub bundle_price_cents: i64,
    pub total_list_price_cents: i64,
    pub total_discount_cents: i64,
    pub blended_discount_bps: i64,
    pub allocations: Vec<BundleItemAlloc>,
}

pub fn bundle_allocate(bundle_price_cents: i64, items_json: &str) -> WsnResult<BundleAllocateResult> {
    if bundle_price_cents < 0 {
        return Err(WsnError::invalid("bundle_price_cents must be >= 0"));
    }
    let items: Vec<BundleItemInput> = serde_json::from_str(items_json)
        .map_err(|e| WsnError::invalid(format!("invalid items_json: {e}")))?;
    if items.is_empty() {
        return Err(WsnError::invalid("items_json must contain at least one item"));
    }

    let mut list_totals: Vec<i128> = Vec::with_capacity(items.len());
    let mut sum_list: i128 = 0;
    for it in &items {
        if it.sku.trim().is_empty() {
            return Err(WsnError::invalid("item sku must not be empty"));
        }
        if it.qty <= 0 {
            return Err(WsnError::invalid("item qty must be > 0"));
        }
        if it.list_unit_price_cents < 0 {
            return Err(WsnError::invalid("list_unit_price_cents must be >= 0"));
        }
        let lt = (it.qty as i128)
            .checked_mul(it.list_unit_price_cents as i128)
            .ok_or_else(|| WsnError::invalid("overflow in list total"))?;
        sum_list = sum_list
            .checked_add(lt)
            .ok_or_else(|| WsnError::invalid("overflow in total_list_price_cents"))?;
        list_totals.push(lt);
    }
    if sum_list <= 0 {
        return Err(WsnError::invalid("total list price must be > 0"));
    }

    let allocs = allocate_cents_i128(bundle_price_cents as i128, &list_totals)?;
    let total_discount = sum_list - (bundle_price_cents as i128);
    let blended_bps = round_div_i128(total_discount * 10_000, sum_list)?;

    let mut out = Vec::with_capacity(items.len());
    for ((it, &lt), &al) in items.iter().zip(list_totals.iter()).zip(allocs.iter()) {
        let w_bps = round_div_i128(lt * 10_000, sum_list)?;
        let disc = lt - al;
        out.push(BundleItemAlloc {
            sku: it.sku.clone(),
            qty: it.qty,
            list_total_cents: to_i64(lt)?,
            weight_bps: to_i64(w_bps)?,
            allocated_cents: to_i64(al)?,
            allocated_unit_cents: round4((al as f64) / (it.qty as f64)),
            discount_cents: to_i64(disc)?,
        });
    }

    Ok(BundleAllocateResult {
        bundle_price_cents,
        total_list_price_cents: to_i64(sum_list)?,
        total_discount_cents: to_i64(total_discount)?,
        blended_discount_bps: to_i64(blended_bps)?,
        allocations: out,
    })
}

// ---------------------------------------------------------------------------
// 3. Promotion conflict resolution (wsn_promo_resolve)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct PromoInput {
    pub id: String,
    pub kind: String, // "percent_bps" | "fixed_cents"
    pub value: i64,
    pub priority: i32, // lower number = higher priority
    #[serde(default)]
    pub stackable: bool,
    pub exclusive_group: Option<String>,
    #[serde(default)]
    pub min_spend_cents: i64,
    pub max_discount_cents: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct AppliedPromo {
    pub id: String,
    pub priority: i32,
    pub kind: String,
    pub discount_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct RejectedPromo {
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Serialize)]
pub struct PromoResolveResult {
    pub base_price_cents: i64,
    pub final_price_cents: i64,
    pub total_discount_cents: i64,
    pub effective_discount_bps: i64,
    pub strategy: String,
    pub applied_promos: Vec<AppliedPromo>,
    pub rejected_promos: Vec<RejectedPromo>,
}

fn eval_promo_discount(current_price: i128, p: &PromoInput) -> WsnResult<i128> {
    let raw = match p.kind.as_str() {
        "percent_bps" => {
            if !(0..=10_000).contains(&p.value) {
                return Err(WsnError::invalid("percent_bps value must be in 0..=10000"));
            }
            round_bps_i128(current_price, p.value as i128)?
        }
        "fixed_cents" => {
            if p.value < 0 {
                return Err(WsnError::invalid("fixed_cents value must be >= 0"));
            }
            p.value as i128
        }
        _ => {
            return Err(WsnError::invalid(
                "promo kind must be 'percent_bps' or 'fixed_cents'",
            ));
        }
    };
    let capped = match p.max_discount_cents {
        Some(cap) => {
            if cap < 0 {
                return Err(WsnError::invalid("max_discount_cents must be >= 0"));
            }
            raw.min(cap as i128)
        }
        None => raw,
    };
    Ok(capped.min(current_price).max(0))
}

pub fn promo_resolve(base_price_cents: i64, promos_json: &str) -> WsnResult<PromoResolveResult> {
    if base_price_cents <= 0 {
        return Err(WsnError::invalid("base_price_cents must be > 0"));
    }
    let mut promos: Vec<PromoInput> = serde_json::from_str(promos_json)
        .map_err(|e| WsnError::invalid(format!("invalid promos_json: {e}")))?;

    for p in &promos {
        if p.id.trim().is_empty() {
            return Err(WsnError::invalid("promo id must not be empty"));
        }
        if p.min_spend_cents < 0 {
            return Err(WsnError::invalid("min_spend_cents must be >= 0"));
        }
        // Validate promo kind & value upfront even if ineligible
        let _ = eval_promo_discount(base_price_cents as i128, p)?;
    }

    // Deterministic priority order: priority ASC, id ASC
    promos.sort_by(|a, b| a.priority.cmp(&b.priority).then_with(|| a.id.cmp(&b.id)));

    let mut ineligible: Vec<RejectedPromo> = Vec::new();
    let mut eligible: Vec<PromoInput> = Vec::new();

    for p in promos {
        if base_price_cents < p.min_spend_cents {
            ineligible.push(RejectedPromo {
                id: p.id,
                reason: "below_min_spend".to_string(),
            });
        } else {
            eligible.push(p);
        }
    }

    // Candidate A: best single non-stackable promo (highest discount, tie-break priority ASC, id ASC)
    let mut best_single: Option<(PromoInput, i128)> = None;
    for p in eligible.iter().filter(|p| !p.stackable) {
        let disc = eval_promo_discount(base_price_cents as i128, p)?;
        let replace = match &best_single {
            None => true,
            Some((cur_p, cur_d)) => {
                disc > *cur_d
                    || (disc == *cur_d
                        && (p.priority < cur_p.priority
                            || (p.priority == cur_p.priority && p.id < cur_p.id)))
            }
        };
        if replace {
            best_single = Some((p.clone(), disc));
        }
    }

    // Candidate B: deterministic stackable chain (at most one per exclusive_group, highest priority wins)
    let mut used_groups: BTreeMap<String, String> = BTreeMap::new();
    let mut stack_applied: Vec<(PromoInput, i128)> = Vec::new();
    let mut stack_group_rejected: Vec<RejectedPromo> = Vec::new();
    let mut running_price = base_price_cents as i128;

    for p in eligible.iter().filter(|p| p.stackable) {
        if let Some(grp) = &p.exclusive_group {
            if used_groups.contains_key(grp) {
                stack_group_rejected.push(RejectedPromo {
                    id: p.id.clone(),
                    reason: format!("exclusive_group_conflict:{grp}"),
                });
                continue;
            }
            used_groups.insert(grp.clone(), p.id.clone());
        }
        let disc = eval_promo_discount(running_price, p)?;
        running_price -= disc;
        stack_applied.push((p.clone(), disc));
    }
    let stack_total_disc: i128 = stack_applied.iter().map(|(_, d)| *d).sum();

    let single_disc = best_single.as_ref().map(|(_, d)| *d).unwrap_or(-1);
    let use_single = if best_single.is_some() && !stack_applied.is_empty() {
        if single_disc != stack_total_disc {
            single_disc > stack_total_disc
        } else {
            // Tie-break by highest priority (lowest priority number)
            let sp = best_single.as_ref().unwrap().0.priority;
            let stp = stack_applied[0].0.priority;
            sp <= stp
        }
    } else {
        best_single.is_some() && stack_applied.is_empty()
    };

    let mut applied = Vec::new();
    let mut rejected = ineligible;
    let total_disc: i128;
    let strategy: String;

    if use_single {
        let (winner, w_disc) = best_single.unwrap();
        strategy = "best_non_stackable".to_string();
        total_disc = w_disc;
        applied.push(AppliedPromo {
            id: winner.id.clone(),
            priority: winner.priority,
            kind: winner.kind.clone(),
            discount_cents: to_i64(w_disc)?,
        });
        for p in &eligible {
            if p.id != winner.id {
                rejected.push(RejectedPromo {
                    id: p.id.clone(),
                    reason: "superseded_by_non_stackable".to_string(),
                });
            }
        }
    } else if !stack_applied.is_empty() {
        strategy = "stackable_priority_chain".to_string();
        total_disc = stack_total_disc;
        let applied_ids: Vec<String> = stack_applied.iter().map(|(p, _)| p.id.clone()).collect();
        for (p, d) in stack_applied {
            applied.push(AppliedPromo {
                id: p.id,
                priority: p.priority,
                kind: p.kind,
                discount_cents: to_i64(d)?,
            });
        }
        rejected.extend(stack_group_rejected);
        for p in &eligible {
            if !p.stackable && !applied_ids.contains(&p.id) {
                rejected.push(RejectedPromo {
                    id: p.id.clone(),
                    reason: "outperformed_by_stackable_chain".to_string(),
                });
            }
        }
    } else {
        strategy = "no_eligible_promo".to_string();
        total_disc = 0;
    }

    rejected.sort_by(|a, b| a.id.cmp(&b.id));
    let final_price = (base_price_cents as i128) - total_disc;
    let eff_bps = round_div_i128(total_disc * 10_000, base_price_cents as i128)?;

    Ok(PromoResolveResult {
        base_price_cents,
        final_price_cents: to_i64(final_price)?,
        total_discount_cents: to_i64(total_disc)?,
        effective_discount_bps: to_i64(eff_bps)?,
        strategy,
        applied_promos: applied,
        rejected_promos: rejected,
    })
}
