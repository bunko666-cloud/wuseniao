-- Live PostgreSQL 19.0 Verification for wuseniao 0.1.0
-- 1. Verify all 15 wsn_* functions are IMMUTABLE + PARALLEL SAFE + STRICT
DO $$
DECLARE
    cnt int;
    bad int;
BEGIN
    SELECT count(*),
           count(*) FILTER (WHERE provolatile <> 'i' OR proparallel <> 's' OR NOT proisstrict)
    INTO cnt, bad
    FROM pg_proc p
    JOIN pg_depend d ON d.objid = p.oid AND d.deptype = 'e'
    JOIN pg_extension e ON e.oid = d.refobjid
    WHERE e.extname = 'wuseniao';

    IF cnt <> 15 THEN
        RAISE EXCEPTION 'Expected 15 wuseniao functions, found %', cnt;
    END IF;
    IF bad <> 0 THEN
        RAISE EXCEPTION 'Found % functions missing IMMUTABLE/PARALLEL SAFE/STRICT', bad;
    END IF;
    RAISE NOTICE 'ATTRIBUTES_OK: 15/15 IMMUTABLE + PARALLEL SAFE + STRICT';
END $$;

-- 2. Verify SQLSTATE 22023 on 8 invalid input cases
DO $$
DECLARE
    caught int := 0;
BEGIN
    -- 1. Tier price non-positive quantity
    BEGIN PERFORM wsn_tier_price(0, '[{"min_qty":1,"max_qty":null,"unit_price_cents":1000}]', 'graduated'); EXCEPTION WHEN SQLSTATE '22023' THEN caught := caught + 1; END;
    -- 2. Bundle allocate negative bundle price
    BEGIN PERFORM wsn_bundle_allocate(-100, '[{"sku":"A","qty":1,"list_unit_price_cents":1000}]'); EXCEPTION WHEN SQLSTATE '22023' THEN caught := caught + 1; END;
    -- 3. Promo resolve invalid kind
    BEGIN PERFORM wsn_promo_resolve(10000, '[{"id":"P1","kind":"bogus","value":100,"priority":1,"stackable":false}]'); EXCEPTION WHEN SQLSTATE '22023' THEN caught := caught + 1; END;
    -- 4. SSP allocate empty obligations
    BEGIN PERFORM wsn_ssp_allocate(100000, '[]'); EXCEPTION WHEN SQLSTATE '22023' THEN caught := caught + 1; END;
    -- 5. Rev schedule invalid periods
    BEGIN PERFORM wsn_rev_schedule(100000, 0, 'straight_line', 1, '[]'); EXCEPTION WHEN SQLSTATE '22023' THEN caught := caught + 1; END;
    -- 6. Contract balance both opening asset and liability > 0
    BEGIN PERFORM wsn_contract_balance(1000, 1000, 500, 500, 500); EXCEPTION WHEN SQLSTATE '22023' THEN caught := caught + 1; END;
    -- 7. Variable consideration probabilities not summing to 10000 bps
    BEGIN PERFORM wsn_var_consideration('[{"amount_cents":10000,"prob_bps":6000}]', 'expected_value', 8000); EXCEPTION WHEN SQLSTATE '22023' THEN caught := caught + 1; END;
    -- 8. Rev cutoff start_date > end_date
    BEGIN PERFORM wsn_rev_cutoff(100000, '2026-04-01', '2026-03-01'); EXCEPTION WHEN SQLSTATE '22023' THEN caught := caught + 1; END;

    IF caught <> 8 THEN
        RAISE EXCEPTION 'Expected 8 SQLSTATE 22023 catches, got %', caught;
    END IF;
    RAISE NOTICE 'SQLSTATE_22023_OK: 8/8';
END $$;
