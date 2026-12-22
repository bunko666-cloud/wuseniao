use clap::{Parser, Subcommand};
use serde::Serialize;
use std::process::ExitCode;
use wuseniao_core::{
    error::WsnError,
    ifrs15::{
        contract_balance, ifrs15_assess, rebate_trueup, rev_cutoff, rev_schedule, ssp_allocate,
        var_consideration,
    },
    pricing::{bundle_allocate, promo_resolve, tier_price},
    saas::{cac_payback, cohort_retention, customer_ltv, mrr_waterfall, nrr_grr},
};

#[derive(Parser)]
#[command(
    name = "wuseniao",
    version,
    about = "Taiwan Barbet (wuseniao) — Commercial Pricing, IFRS 15 Revenue Recognition & SaaS Unit Economics CLI"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand)]
enum Command {
    Version,
    TierPrice {
        #[arg(long)]
        quantity: i64,
        #[arg(long)]
        tiers_json: String,
        #[arg(long)]
        mode: String,
    },
    BundleAllocate {
        #[arg(long)]
        bundle_price_cents: i64,
        #[arg(long)]
        items_json: String,
    },
    PromoResolve {
        #[arg(long)]
        base_price_cents: i64,
        #[arg(long)]
        promos_json: String,
    },
    Ifrs15Assess {
        #[arg(long)]
        contract_json: String,
    },
    SspAllocate {
        #[arg(long)]
        transaction_price_cents: i64,
        #[arg(long)]
        obligations_json: String,
    },
    RevSchedule {
        #[arg(long)]
        allocated_cents: i64,
        #[arg(long)]
        periods: i32,
        #[arg(long)]
        pattern: String,
        #[arg(long, default_value_t = 1)]
        recognition_period: i32,
        #[arg(long, default_value = "[]")]
        weights_json: String,
    },
    ContractBalance {
        #[arg(long)]
        opening_asset_cents: i64,
        #[arg(long)]
        opening_liability_cents: i64,
        #[arg(long)]
        recognized_rev_cents: i64,
        #[arg(long)]
        billed_cents: i64,
        #[arg(long)]
        cash_collected_cents: i64,
    },
    VarConsideration {
        #[arg(long)]
        scenarios_json: String,
        #[arg(long)]
        method: String,
        #[arg(long)]
        constraint_prob_bps: i32,
    },
    RebateTrueup {
        #[arg(long)]
        ytd_billed_cents: i64,
        #[arg(long)]
        ytd_recognized_cents: i64,
        #[arg(long)]
        prior_rebate_accrual_cents: i64,
        #[arg(long)]
        rebate_tiers_json: String,
    },
    RevCutoff {
        #[arg(long)]
        amount_cents: i64,
        #[arg(long)]
        start_date: String,
        #[arg(long)]
        end_date: String,
    },
    MrrWaterfall {
        #[arg(long)]
        prev_mrr_json: String,
        #[arg(long)]
        curr_mrr_json: String,
        #[arg(long, default_value = "[]")]
        reactivated_ids_json: String,
    },
    NrrGrr {
        #[arg(long)]
        beginning_mrr_cents: i64,
        #[arg(long)]
        expansion_mrr_cents: i64,
        #[arg(long)]
        contraction_mrr_cents: i64,
        #[arg(long)]
        churn_mrr_cents: i64,
    },
    CustomerLtv {
        #[arg(long)]
        arpa_monthly_cents: i64,
        #[arg(long)]
        gross_margin_bps: i32,
        #[arg(long)]
        monthly_churn_bps: i32,
        #[arg(long, default_value_t = 0)]
        discount_rate_annual_bps: i32,
    },
    CacPayback {
        #[arg(long)]
        sales_marketing_cents: i64,
        #[arg(long)]
        new_customers: i64,
        #[arg(long)]
        arpa_monthly_cents: i64,
        #[arg(long)]
        gross_margin_bps: i32,
        #[arg(long)]
        monthly_churn_bps: i32,
    },
    CohortRetention {
        #[arg(long)]
        cohort_mrr_json: String,
    },
}

fn emit<T: Serialize>(res: Result<T, WsnError>) -> ExitCode {
    match res {
        Ok(v) => match serde_json::to_string(&v) {
            Ok(s) => {
                println!("{s}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.cmd {
        Command::Version => {
            println!("wuseniao {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Command::TierPrice {
            quantity,
            tiers_json,
            mode,
        } => emit(tier_price(quantity, &tiers_json, &mode)),
        Command::BundleAllocate {
            bundle_price_cents,
            items_json,
        } => emit(bundle_allocate(bundle_price_cents, &items_json)),
        Command::PromoResolve {
            base_price_cents,
            promos_json,
        } => emit(promo_resolve(base_price_cents, &promos_json)),
        Command::Ifrs15Assess { contract_json } => emit(ifrs15_assess(&contract_json)),
        Command::SspAllocate {
            transaction_price_cents,
            obligations_json,
        } => emit(ssp_allocate(transaction_price_cents, &obligations_json)),
        Command::RevSchedule {
            allocated_cents,
            periods,
            pattern,
            recognition_period,
            weights_json,
        } => emit(rev_schedule(
            allocated_cents,
            periods,
            &pattern,
            recognition_period,
            &weights_json,
        )),
        Command::ContractBalance {
            opening_asset_cents,
            opening_liability_cents,
            recognized_rev_cents,
            billed_cents,
            cash_collected_cents,
        } => emit(contract_balance(
            opening_asset_cents,
            opening_liability_cents,
            recognized_rev_cents,
            billed_cents,
            cash_collected_cents,
        )),
        Command::VarConsideration {
            scenarios_json,
            method,
            constraint_prob_bps,
        } => emit(var_consideration(&scenarios_json, &method, constraint_prob_bps)),
        Command::RebateTrueup {
            ytd_billed_cents,
            ytd_recognized_cents,
            prior_rebate_accrual_cents,
            rebate_tiers_json,
        } => emit(rebate_trueup(
            ytd_billed_cents,
            ytd_recognized_cents,
            prior_rebate_accrual_cents,
            &rebate_tiers_json,
        )),
        Command::RevCutoff {
            amount_cents,
            start_date,
            end_date,
        } => emit(rev_cutoff(amount_cents, &start_date, &end_date)),
        Command::MrrWaterfall {
            prev_mrr_json,
            curr_mrr_json,
            reactivated_ids_json,
        } => emit(mrr_waterfall(&prev_mrr_json, &curr_mrr_json, &reactivated_ids_json)),
        Command::NrrGrr {
            beginning_mrr_cents,
            expansion_mrr_cents,
            contraction_mrr_cents,
            churn_mrr_cents,
        } => emit(nrr_grr(
            beginning_mrr_cents,
            expansion_mrr_cents,
            contraction_mrr_cents,
            churn_mrr_cents,
        )),
        Command::CustomerLtv {
            arpa_monthly_cents,
            gross_margin_bps,
            monthly_churn_bps,
            discount_rate_annual_bps,
        } => emit(customer_ltv(
            arpa_monthly_cents,
            gross_margin_bps,
            monthly_churn_bps,
            discount_rate_annual_bps,
        )),
        Command::CacPayback {
            sales_marketing_cents,
            new_customers,
            arpa_monthly_cents,
            gross_margin_bps,
            monthly_churn_bps,
        } => emit(cac_payback(
            sales_marketing_cents,
            new_customers,
            arpa_monthly_cents,
            gross_margin_bps,
            monthly_churn_bps,
        )),
        Command::CohortRetention { cohort_mrr_json } => emit(cohort_retention(&cohort_mrr_json)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_all_subcommands() {
        let c = Cli::try_parse_from(["wuseniao", "version"]).unwrap();
        assert!(matches!(c.cmd, Command::Version));
        let c2 = Cli::try_parse_from([
            "wuseniao",
            "nrr-grr",
            "--beginning-mrr-cents",
            "100000",
            "--expansion-mrr-cents",
            "20000",
            "--contraction-mrr-cents",
            "5000",
            "--churn-mrr-cents",
            "5000",
        ])
        .unwrap();
        assert!(matches!(c2.cmd, Command::NrrGrr { .. }));
    }
}
