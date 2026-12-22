#!/usr/bin/env python3
import json
import subprocess
import sys

CLI = "/workspace/2026/12/22/wuseniao/target/release/wuseniao"

def run_pg(sql: str):
    out = subprocess.check_output(
        ["sudo", "-u", "postgres", "psql", "-p", "5432", "-d", "postgres", "-tAc", sql],
        text=True,
    ).strip()
    return json.loads(out)

def run_cli(args):
    out = subprocess.check_output([CLI, *args], text=True).strip()
    return json.loads(out)

TIERS = '[{"min_qty":1,"max_qty":100,"unit_price_cents":1200},{"min_qty":101,"max_qty":500,"unit_price_cents":950},{"min_qty":501,"max_qty":null,"unit_price_cents":750}]'
BUNDLE = '[{"sku":"PLATFORM","qty":1,"list_unit_price_cents":600000},{"sku":"AI-COPILOT","qty":2,"list_unit_price_cents":150000},{"sku":"SUPPORT","qty":1,"list_unit_price_cents":100000}]'
PROMOS = '[{"id":"ANNUAL15","kind":"percent_bps","value":1500,"priority":1,"stackable":true,"exclusive_group":"TERM"},{"id":"PARTNER20","kind":"percent_bps","value":2000,"priority":2,"stackable":false,"min_spend_cents":400000},{"id":"LAUNCH25K","kind":"fixed_cents","value":25000,"priority":3,"stackable":true}]'
CONTRACT = '{"contract_id":"ENT-2026-088","approved":true,"rights_identifiable":true,"payment_terms_identifiable":true,"commercial_substance":true,"collectibility_probable":true,"fixed_consideration_cents":12000000,"variable_constrained_cents":500000,"payable_to_customer_cents":0,"financing_component_cents":0,"obligations":[{"id":"SAAS","distinct":true,"pattern":"over_time","ssp_cents":10800000},{"id":"IMPL","distinct":true,"pattern":"point_in_time","ssp_cents":3200000}]}'
OBLIGS = '[{"id":"SAAS","ssp_cents":10800000,"ssp_method":"observable","pattern":"over_time"},{"id":"IMPL","ssp_cents":3200000,"ssp_method":"adjusted_market","pattern":"point_in_time"}]'
SCENARIOS = '[{"amount_cents":1000000,"prob_bps":4500},{"amount_cents":500000,"prob_bps":3500},{"amount_cents":0,"prob_bps":2000}]'
REBATES = '[{"min_volume_cents":5000000,"rebate_bps":200},{"min_volume_cents":12000000,"rebate_bps":450}]'
PREV_MRR = '[{"customer_id":"C1","mrr_cents":200000},{"customer_id":"C2","mrr_cents":150000},{"customer_id":"C3","mrr_cents":100000}]'
CURR_MRR = '[{"customer_id":"C1","mrr_cents":260000},{"customer_id":"C2","mrr_cents":120000},{"customer_id":"C4","mrr_cents":180000},{"customer_id":"C5","mrr_cents":90000}]'
COHORT = '[{"period":0,"customers":100,"mrr_cents":2000000},{"period":1,"customers":96,"mrr_cents":1980000},{"period":2,"customers":93,"mrr_cents":2010000},{"period":3,"customers":91,"mrr_cents":2050000}]'

CASES = [
    ("wsn_tier_price", f"SELECT wsn_tier_price(250, '{TIERS}', 'graduated')",
     ["tier-price", "--quantity", "250", "--tiers-json", TIERS, "--mode", "graduated"]),
    ("wsn_bundle_allocate", f"SELECT wsn_bundle_allocate(850000, '{BUNDLE}')",
     ["bundle-allocate", "--bundle-price-cents", "850000", "--items-json", BUNDLE]),
    ("wsn_promo_resolve", f"SELECT wsn_promo_resolve(500000, '{PROMOS}')",
     ["promo-resolve", "--base-price-cents", "500000", "--promos-json", PROMOS]),
    ("wsn_ifrs15_assess", f"SELECT wsn_ifrs15_assess('{CONTRACT}')",
     ["ifrs15-assess", "--contract-json", CONTRACT]),
    ("wsn_ssp_allocate", f"SELECT wsn_ssp_allocate(12500000, '{OBLIGS}')",
     ["ssp-allocate", "--transaction-price-cents", "12500000", "--obligations-json", OBLIGS]),
    ("wsn_rev_schedule", "SELECT wsn_rev_schedule(9642857, 12, 'straight_line', 1, '[]')",
     ["rev-schedule", "--allocated-cents", "9642857", "--periods", "12", "--pattern", "straight_line", "--recognition-period", "1", "--weights-json", "[]"]),
    ("wsn_contract_balance", "SELECT wsn_contract_balance(0, 9642857, 3214286, 0, 0)",
     ["contract-balance", "--opening-asset-cents", "0", "--opening-liability-cents", "9642857", "--recognized-rev-cents", "3214286", "--billed-cents", "0", "--cash-collected-cents", "0"]),
    ("wsn_var_consideration", f"SELECT wsn_var_consideration('{SCENARIOS}', 'expected_value', 8000)",
     ["var-consideration", "--scenarios-json", SCENARIOS, "--method", "expected_value", "--constraint-prob-bps", "8000"]),
    ("wsn_rebate_trueup", f"SELECT wsn_rebate_trueup(15000000, 14200000, 300000, '{REBATES}')",
     ["rebate-trueup", "--ytd-billed-cents", "15000000", "--ytd-recognized-cents", "14200000", "--prior-rebate-accrual-cents", "300000", "--rebate-tiers-json", REBATES]),
    ("wsn_rev_cutoff", "SELECT wsn_rev_cutoff(1200000, '2026-01-16', '2026-04-15')",
     ["rev-cutoff", "--amount-cents", "1200000", "--start-date", "2026-01-16", "--end-date", "2026-04-15"]),
    ("wsn_mrr_waterfall", f"SELECT wsn_mrr_waterfall('{PREV_MRR}', '{CURR_MRR}', '[\"C5\"]')",
     ["mrr-waterfall", "--prev-mrr-json", PREV_MRR, "--curr-mrr-json", CURR_MRR, "--reactivated-ids-json", '["C5"]']),
    ("wsn_nrr_grr", "SELECT wsn_nrr_grr(10000000, 1850000, 250000, 400000)",
     ["nrr-grr", "--beginning-mrr-cents", "10000000", "--expansion-mrr-cents", "1850000", "--contraction-mrr-cents", "250000", "--churn-mrr-cents", "400000"]),
    ("wsn_customer_ltv", "SELECT wsn_customer_ltv(250000, 8200, 150, 1000)",
     ["customer-ltv", "--arpa-monthly-cents", "250000", "--gross-margin-bps", "8200", "--monthly-churn-bps", "150", "--discount-rate-annual-bps", "1000"]),
    ("wsn_cac_payback", "SELECT wsn_cac_payback(18000000, 12, 250000, 8200, 150)",
     ["cac-payback", "--sales-marketing-cents", "18000000", "--new-customers", "12", "--arpa-monthly-cents", "250000", "--gross-margin-bps", "8200", "--monthly-churn-bps", "150"]),
    ("wsn_cohort_retention", f"SELECT wsn_cohort_retention('{COHORT}')",
     ["cohort-retention", "--cohort-mrr-json", COHORT]),
]

passed = 0
for name, sql, cli_args in CASES:
    pg_val = run_pg(sql)
    cli_val = run_cli(cli_args)
    if pg_val != cli_val:
        print(f"MISMATCH {name}:\n  PG : {pg_val}\n  CLI: {cli_val}")
        sys.exit(1)
    passed += 1
    print(f"PARITY_OK [{passed:2d}/15] {name}")

print(f"ALL_PARITY_OK: {passed}/15")
