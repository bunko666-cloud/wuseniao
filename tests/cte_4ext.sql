-- Four-Extension Revenue Accounting Closed-Loop Single SQL CTE
-- wuseniao (#31) x huanghoudiao (#18) x lanfuxian (#28, substituting for uninstalled meihualu) x shuita (#19)
WITH
pricing AS (
    SELECT
        wsn_tier_price(
            250,
            '[{"min_qty":1,"max_qty":100,"unit_price_cents":12000},{"min_qty":101,"max_qty":500,"unit_price_cents":9500},{"min_qty":501,"max_qty":null,"unit_price_cents":7500}]',
            'graduated'
        ) AS seat_quote
),
promo AS (
    SELECT
        seat_quote,
        wsn_promo_resolve(
            (seat_quote->>'total_cents')::bigint,
            '[{"id":"ANNUAL12","kind":"percent_bps","value":1200,"priority":1,"stackable":true,"exclusive_group":"TERM"},{"id":"PARTNER15","kind":"percent_bps","value":1500,"priority":2,"stackable":false,"min_spend_cents":2000000},{"id":"LAUNCH50K","kind":"fixed_cents","value":50000,"priority":3,"stackable":true}]'
        ) AS net_quote,
        wsn_var_consideration(
            '[{"amount_cents":300000,"prob_bps":4500},{"amount_cents":150000,"prob_bps":3500},{"amount_cents":0,"prob_bps":2000}]',
            'expected_value',
            8000
        ) AS var_bonus
    FROM pricing
),
ifrs15_alloc AS (
    SELECT
        seat_quote,
        net_quote,
        var_bonus,
        ((net_quote->>'final_price_cents')::bigint * 4 + (var_bonus->>'recognized_estimate_cents')::bigint) AS annual_tx_price_cents,
        wsn_ssp_allocate(
            ((net_quote->>'final_price_cents')::bigint * 4 + (var_bonus->>'recognized_estimate_cents')::bigint),
            '[{"id":"SAAS","ssp_cents":9000000,"ssp_method":"observable","pattern":"over_time"},{"id":"IMPL","ssp_cents":1800000,"ssp_method":"adjusted_market","pattern":"point_in_time"},{"id":"SUP","ssp_cents":1200000,"ssp_method":"cost_plus","pattern":"over_time"}]'
        ) AS ssp
    FROM promo
),
ifrs15_recog AS (
    SELECT
        *,
        wsn_rev_schedule(
            (ssp->'allocations'->0->>'allocated_cents')::bigint,
            12,
            'straight_line',
            1,
            '[]'
        ) AS saas_sched,
        wsn_rev_schedule(
            (ssp->'allocations'->2->>'allocated_cents')::bigint,
            12,
            'straight_line',
            1,
            '[]'
        ) AS sup_sched,
        wsn_nrr_grr(8500000, 1650000, 200000, 350000) AS saas_retention
    FROM ifrs15_alloc
),
q1_ledger AS (
    SELECT
        *,
        (
            (saas_sched->'schedule'->0->>'recognized_cents')::bigint
            + (saas_sched->'schedule'->1->>'recognized_cents')::bigint
            + (saas_sched->'schedule'->2->>'recognized_cents')::bigint
            + (sup_sched->'schedule'->0->>'recognized_cents')::bigint
            + (sup_sched->'schedule'->1->>'recognized_cents')::bigint
            + (sup_sched->'schedule'->2->>'recognized_cents')::bigint
            + (ssp->'allocations'->1->>'allocated_cents')::bigint
        ) AS q1_recognized_cents
    FROM ifrs15_recog
),
balances AS (
    SELECT
        *,
        wsn_contract_balance(
            0,
            0,
            q1_recognized_cents,
            annual_tx_price_cents,
            (annual_tx_price_cents * 75) / 100
        ) AS cb,
        -- huanghoudiao #18: Q1 Budget vs Actual Revenue PVM Variance (in USD)
        hhd_variance_pvm(
            220.0,
            175.0,
            250.0,
            (q1_recognized_cents::double precision / 100.0) / 250.0
        ) AS pvm_variance
    FROM q1_ledger
),
credit_and_fx AS (
    SELECT
        *,
        -- lanfuxian #28: IFRS 9 AR Aging ECL on uncollected Q1 receivables (in USD)
        lfx_ar_aging_ecl(
            jsonb_build_array(
                jsonb_build_object('bucket', '0-30d', 'amount', round(((cb->>'ar_net_change_cents')::numeric * 0.70) / 100.0, 2)),
                jsonb_build_object('bucket', '31-60d', 'amount', round(((cb->>'ar_net_change_cents')::numeric * 0.30) / 100.0, 2))
            ),
            ARRAY[0.012, 0.045]
        ) AS ar_ecl
    FROM balances
),
consolidated AS (
    SELECT
        *,
        -- shuita #19: IAS 21 FX Translation USD -> TWD (average 32.10 for P&L, closing 32.45 for B/S)
        sht_translate_ias21(
            jsonb_build_array(
                jsonb_build_object('code', '4100-REV', 'category', 'revenue', 'local_amount', round(q1_recognized_cents::numeric / 100.0, 2)),
                jsonb_build_object('code', '2200-DEFERRED', 'category', 'liability', 'local_amount', round((cb->>'closing_contract_liability_cents')::numeric / 100.0, 2)),
                jsonb_build_object('code', '1120-AR-NET', 'category', 'asset', 'local_amount', round(((cb->>'ar_net_change_cents')::numeric / 100.0) - (ar_ecl->>'total_ecl')::numeric, 2))
            ),
            '{"closing": 32.45, "average": 32.10, "historical": 31.80}'::jsonb
        ) AS ias21_twd
    FROM credit_and_fx
)
SELECT jsonb_pretty(
    jsonb_build_object(
        'wuseniao_31_pricing', jsonb_build_object(
            'gross_quote_cents', (seat_quote->>'total_cents')::bigint,
            'promo_strategy', net_quote->>'strategy',
            'net_quote_cents', (net_quote->>'final_price_cents')::bigint,
            'constrained_var_bonus_cents', (var_bonus->>'recognized_estimate_cents')::bigint,
            'annual_transaction_price_cents', annual_tx_price_cents
        ),
        'wuseniao_31_ifrs15', jsonb_build_object(
            'ssp_discount_bps', (ssp->>'discount_bps')::bigint,
            'saas_allocated_cents', (ssp->'allocations'->0->>'allocated_cents')::bigint,
            'impl_allocated_cents', (ssp->'allocations'->1->>'allocated_cents')::bigint,
            'sup_allocated_cents', (ssp->'allocations'->2->>'allocated_cents')::bigint,
            'q1_recognized_rev_cents', q1_recognized_cents,
            'closing_contract_liability_cents', (cb->>'closing_contract_liability_cents')::bigint,
            'ending_ar_cents', (cb->>'ar_net_change_cents')::bigint,
            'nrr_pct', (saas_retention->>'nrr_pct')::numeric,
            'grr_pct', (saas_retention->>'grr_pct')::numeric
        ),
        'huanghoudiao_18_pvm_usd', pvm_variance,
        'lanfuxian_28_ar_ecl_usd', ar_ecl,
        'shuita_19_ias21_twd', ias21_twd
    )
) AS four_ext_revenue_loop
FROM consolidated;
