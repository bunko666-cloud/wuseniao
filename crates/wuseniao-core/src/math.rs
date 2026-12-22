use crate::error::{WsnError, WsnResult};

/// Deterministic half-away-from-zero integer division for i128.
pub fn round_div_i128(num: i128, den: i128) -> WsnResult<i128> {
    if den == 0 {
        return Err(WsnError::invalid("division by zero"));
    }
    let (n, d) = if den < 0 { (-num, -den) } else { (num, den) };
    let half = d / 2;
    let q = if n >= 0 {
        (n + half) / d
    } else {
        (n - half) / d
    };
    Ok(q)
}

/// Multiply amount by basis points (bps / 10_000) with half-away-from-zero rounding.
pub fn round_bps_i128(amount: i128, bps: i128) -> WsnResult<i128> {
    let prod = amount
        .checked_mul(bps)
        .ok_or_else(|| WsnError::invalid("integer overflow in bps multiplication"))?;
    round_div_i128(prod, 10_000)
}

/// Convert i128 to i64 with overflow check.
pub fn to_i64(val: i128) -> WsnResult<i64> {
    i64::try_from(val).map_err(|_| WsnError::invalid("monetary result overflows i64"))
}

/// Round f64 to 4 decimal places deterministically.
pub fn round4(x: f64) -> f64 {
    if !x.is_finite() {
        return 0.0;
    }
    let r = (x * 10_000.0).round() / 10_000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// Round f64 to 6 decimal places deterministically.
pub fn round6(x: f64) -> f64 {
    if !x.is_finite() {
        return 0.0;
    }
    let r = (x * 1_000_000.0).round() / 1_000_000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// Validate a floating-point number is finite.
pub fn check_finite(x: f64, name: &str) -> WsnResult<f64> {
    if !x.is_finite() {
        return Err(WsnError::invalid(format!("{name} must be finite")));
    }
    Ok(x)
}

/// Largest-remainder (Hamilton) integer cent allocation over non-negative i128 weights.
/// Guarantees sum(result) == total_cents exactly with zero penny drift.
/// Ties in remainder break deterministically by lowest index.
pub fn allocate_cents_i128(total_cents: i128, weights: &[i128]) -> WsnResult<Vec<i128>> {
    if weights.is_empty() {
        return Err(WsnError::invalid("weights must not be empty"));
    }
    let mut sum_w: i128 = 0;
    for &w in weights {
        if w < 0 {
            return Err(WsnError::invalid("allocation weight must be non-negative"));
        }
        sum_w = sum_w
            .checked_add(w)
            .ok_or_else(|| WsnError::invalid("allocation weight sum overflow"))?;
    }
    if sum_w <= 0 {
        return Err(WsnError::invalid("total allocation weight must be positive"));
    }

    let sign = if total_cents < 0 { -1_i128 } else { 1_i128 };
    let abs_total = total_cents.unsigned_abs() as i128;

    let mut floors = Vec::with_capacity(weights.len());
    let mut remainders: Vec<(usize, i128)> = Vec::with_capacity(weights.len());
    let mut sum_floor: i128 = 0;

    for (idx, &w) in weights.iter().enumerate() {
        let num = abs_total
            .checked_mul(w)
            .ok_or_else(|| WsnError::invalid("overflow during cent allocation"))?;
        let q = num / sum_w;
        let r = num % sum_w;
        floors.push(q);
        remainders.push((idx, r));
        sum_floor += q;
    }

    let leftover = (abs_total - sum_floor) as usize;
    remainders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    for &(idx, _) in remainders.iter().take(leftover) {
        floors[idx] += 1;
    }

    if sign < 0 {
        for v in &mut floors {
            *v = -*v;
        }
    }
    Ok(floors)
}
