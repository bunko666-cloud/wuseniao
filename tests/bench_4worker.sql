-- PostgreSQL 19.0 1-Worker vs 4-Worker Parallel Seq Scan Benchmarks for wuseniao 0.1.0
DROP TABLE IF EXISTS _wsn_bench_pricing, _wsn_bench_ssp, _wsn_bench_mrr;

CREATE UNLOGGED TABLE _wsn_bench_pricing AS
SELECT
    g AS id,
    (50 + (g % 950))::bigint AS qty,
    format(
        '[{"min_qty":1,"max_qty":100,"unit_price_cents":%s},{"min_qty":101,"max_qty":500,"unit_price_cents":%s},{"min_qty":501,"max_qty":null,"unit_price_cents":%s}]',
        1200 + (g % 300), 900 + (g % 200), 650 + (g % 150)
    ) AS tiers_json
FROM generate_series(1, 50000) g;

CREATE UNLOGGED TABLE _wsn_bench_ssp AS
SELECT
    g AS id,
    (9500000 + (g % 5000000))::bigint AS tx_price_cents,
    format(
        '[{"id":"SAAS","ssp_cents":%s,"ssp_method":"observable","pattern":"over_time"},{"id":"IMPL","ssp_cents":%s,"ssp_method":"adjusted_market","pattern":"point_in_time"},{"id":"SUP","ssp_cents":%s,"ssp_method":"cost_plus","pattern":"over_time"}]',
        8000000 + (g % 2500000), 2200000 + (g % 800000), 1200000 + (g % 400000)
    ) AS obligations_json
FROM generate_series(1, 50000) g;

CREATE UNLOGGED TABLE _wsn_bench_mrr AS
SELECT
    g AS id,
    format(
        '[{"customer_id":"C1","mrr_cents":%s},{"customer_id":"C2","mrr_cents":%s},{"customer_id":"C3","mrr_cents":%s},{"customer_id":"C4","mrr_cents":%s}]',
        200000 + (g % 50000), 150000 + (g % 40000), 100000 + (g % 30000), 80000 + (g % 20000)
    ) AS prev_json,
    format(
        '[{"customer_id":"C1","mrr_cents":%s},{"customer_id":"C2","mrr_cents":%s},{"customer_id":"C4","mrr_cents":%s},{"customer_id":"C5","mrr_cents":%s},{"customer_id":"C6","mrr_cents":%s}]',
        240000 + (g % 50000), 130000 + (g % 30000), 80000 + (g % 20000), 160000 + (g % 45000), 95000 + (g % 25000)
    ) AS curr_json
FROM generate_series(1, 20000) g;

ANALYZE _wsn_bench_pricing, _wsn_bench_ssp, _wsn_bench_mrr;

-- Benchmark 1: wsn_tier_price (50,000 pricing rows)
SET max_parallel_workers_per_gather = 0;
SELECT '=== BENCH 1: wsn_tier_price 50,000 rows (1 worker) ===' AS label;
EXPLAIN (ANALYZE, BUFFERS OFF, SUMMARY ON)
SELECT count(*), sum((wsn_tier_price(qty, tiers_json, 'graduated')->>'total_cents')::bigint)
FROM _wsn_bench_pricing;

SET max_parallel_workers_per_gather = 4;
SET parallel_setup_cost = 0;
SET parallel_tuple_cost = 0;
SET min_parallel_table_scan_size = 0;
SELECT '=== BENCH 1: wsn_tier_price 50,000 rows (4 workers) ===' AS label;
EXPLAIN (ANALYZE, BUFFERS OFF, SUMMARY ON)
SELECT count(*), sum((wsn_tier_price(qty, tiers_json, 'graduated')->>'total_cents')::bigint)
FROM _wsn_bench_pricing;

-- Benchmark 2: wsn_ssp_allocate (50,000 IFRS 15 allocation rows)
SET max_parallel_workers_per_gather = 0;
SELECT '=== BENCH 2: wsn_ssp_allocate 50,000 rows (1 worker) ===' AS label;
EXPLAIN (ANALYZE, BUFFERS OFF, SUMMARY ON)
SELECT count(*), sum((wsn_ssp_allocate(tx_price_cents, obligations_json)->>'total_discount_cents')::bigint)
FROM _wsn_bench_ssp;

SET max_parallel_workers_per_gather = 4;
SELECT '=== BENCH 2: wsn_ssp_allocate 50,000 rows (4 workers) ===' AS label;
EXPLAIN (ANALYZE, BUFFERS OFF, SUMMARY ON)
SELECT count(*), sum((wsn_ssp_allocate(tx_price_cents, obligations_json)->>'total_discount_cents')::bigint)
FROM _wsn_bench_ssp;

-- Benchmark 3: wsn_mrr_waterfall (20,000 subscription waterfall rows)
SET max_parallel_workers_per_gather = 0;
SELECT '=== BENCH 3: wsn_mrr_waterfall 20,000 rows (1 worker) ===' AS label;
EXPLAIN (ANALYZE, BUFFERS OFF, SUMMARY ON)
SELECT count(*), sum((wsn_mrr_waterfall(prev_json, curr_json, '["C6"]')->>'ending_mrr_cents')::bigint)
FROM _wsn_bench_mrr;

SET max_parallel_workers_per_gather = 4;
SELECT '=== BENCH 3: wsn_mrr_waterfall 20,000 rows (4 workers) ===' AS label;
EXPLAIN (ANALYZE, BUFFERS OFF, SUMMARY ON)
SELECT count(*), sum((wsn_mrr_waterfall(prev_json, curr_json, '["C6"]')->>'ending_mrr_cents')::bigint)
FROM _wsn_bench_mrr;

DROP TABLE _wsn_bench_pricing, _wsn_bench_ssp, _wsn_bench_mrr;
