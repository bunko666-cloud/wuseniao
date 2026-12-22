# 五色鳥（wuseniao）v0.1.0

![五色鳥 wuseniao Logo](docs/images/wuseniao-logo.png)

**台灣野生動物 PostgreSQL 19 擴充套件家族 #31** — 純 Rust 打造的商業定價、IFRS 15 / ASC 606 收益認列與訂閱制 SaaS 單位經濟引擎（函式前綴 `wsn_`）。

![五色鳥 wuseniao Hero](docs/images/wuseniao-hero.jpg)

## 核心特色

- **純 Rust 三層工作區**：`wuseniao-core`（核心計算引擎）＋ `wuseniao-pg`（PostgreSQL 19 pgrx 0.19.5 擴充）＋ `wuseniao-cli`（獨立命令列工具）。
- **零 OpenSSL、零外部執行期依賴**：`ldd` 僅連結系統 `libgcc_s`、`libm`、`libc`。
- **整數分（`i128` 定點）與最大餘數法零尾差配置**：金額一律以整數分計算，SSP 分攤、組合定價、遞延收入攤銷與跨月切帳保證加總精確等於總額。
- **PostgreSQL 19 平行掃描全支援**：15 支 `wsn_*` 函式全數標註 `IMMUTABLE + PARALLEL SAFE + STRICT`，不合法輸入一律拋出 `SQLSTATE 22023`。
- **PG 19.0 與 CLI 15/15 位元級一致**：同一核心 crate 編譯，實測 JSON 輸出 15/15 完全吻合。

## 15 支 `wsn_*` 函式一覽

| 編號 | 模組 | 函式簽章 | 核心能力 |
|---:|---|---|---|
| 1 | 商業定價 | `wsn_tier_price(quantity bigint, tiers_json text, mode text) → jsonb` | 多階梯／用量定價（`graduated`、`volume`、`stairstep`），回傳總額、有效單價、邊際單價與分段明細 |
| 2 | 商業定價 | `wsn_bundle_allocate(bundle_price_cents bigint, items_json text) → jsonb` | 組合與套裝價格依牌價比例分攤，最大餘數法零尾差配置 |
| 3 | 商業定價 | `wsn_promo_resolve(base_price_cents bigint, promos_json text) → jsonb` | 促銷規則衝突決定性仲裁（優先權、可否疊加、互斥群組、最低消費與折扣上限） |
| 4 | IFRS 15 | `wsn_ifrs15_assess(contract_json text) → jsonb` | IFRS 15 五步驟合約評估摘要（IFRS 15.9 五要件檢核、履約義務彙總、交易價格與認列資格判定） |
| 5 | IFRS 15 | `wsn_ssp_allocate(transaction_price_cents bigint, obligations_json text) → jsonb` | IFRS 15.73–76 單獨售價（SSP）交易價格分攤（`observable` / `adjusted_market` / `cost_plus` / `residual`） |
| 6 | IFRS 15 | `wsn_rev_schedule(allocated_cents bigint, periods int, pattern text, recognition_period int, weights_json text) → jsonb` | 遞延收入與認列排程：隨時間（`straight_line` / `usage_weighted` / `cost_to_cost`）或於某一時點（`point_in_time`） |
| 7 | IFRS 15 | `wsn_contract_balance(opening_asset_cents, opening_liability_cents, recognized_rev_cents, billed_cents, cash_collected_cents) → jsonb` | IFRS 15.105–109 合約資產／合約負債淨額滾動與應收帳款淨變動 |
| 8 | IFRS 15 | `wsn_var_consideration(scenarios_json text, method text, constraint_prob_bps int) → jsonb` | IFRS 15.50–58 變動對價估計（期望值／最可能金額）與高度很有可能不致重大迴轉之約束上限 |
| 9 | IFRS 15 | `wsn_rebate_trueup(ytd_billed_cents, ytd_recognized_cents, prior_rebate_accrual_cents, rebate_tiers_json text) → jsonb` | 追溯性銷量返利與折扣累計追補調整（IFRS 15.87–88）與退款負債核算 |
| 10 | IFRS 15 | `wsn_rev_cutoff(amount_cents bigint, start_date text, end_date text) → jsonb` | 跨月服務期間營收切帳（精確格里曆含閏年天數比例、零尾差分配至各 `YYYY-MM` 月份） |
| 11 | SaaS 經濟 | `wsn_mrr_waterfall(prev_mrr_json text, curr_mrr_json text, reactivated_ids_json text) → jsonb` | MRR / ARR 變動瀑布（新增、回流、擴張、收縮、流失、淨新增與 SaaS Quick Ratio） |
| 12 | SaaS 經濟 | `wsn_nrr_grr(beginning_mrr_cents, expansion_mrr_cents, contraction_mrr_cents, churn_mrr_cents) → jsonb` | 淨營收留存率（NRR）、總營收留存率（GRR）、淨美元流失率與 12 個月複利年化 NRR |
| 13 | SaaS 經濟 | `wsn_customer_ltv(arpa_monthly_cents, gross_margin_bps, monthly_churn_bps, discount_rate_annual_bps) → jsonb` | 客戶終身價值（簡單 LTV 與折現 DCF LTV）與預期留存月數 |
| 14 | SaaS 經濟 | `wsn_cac_payback(sales_marketing_cents, new_customers, arpa_monthly_cents, gross_margin_bps, monthly_churn_bps) → jsonb` | 獲客成本（CAC）、毛利回收期（月）、LTV/CAC 比率與健康分級（ELITE / HEALTHY / WATCH / AT_RISK） |
| 15 | SaaS 經濟 | `wsn_cohort_retention(cohort_mrr_json text) → jsonb` | 同期群（Cohort）客戶留存率、營收留存率、各期流失率、累計營收與隱含留存期數 |

## JSON 輸入格式說明

- `tiers_json`：`[{"min_qty": 1, "max_qty": 100, "unit_price_cents": 1200, "flat_fee_cents": 0}, {"min_qty": 101, "max_qty": null, "unit_price_cents": 950}]`（須自 1 起始、連續無重疊）
- `items_json`：`[{"sku": "PLATFORM", "qty": 1, "list_unit_price_cents": 600000}]`
- `promos_json`：`[{"id": "ANNUAL15", "kind": "percent_bps", "value": 1500, "priority": 1, "stackable": true, "exclusive_group": "TERM", "min_spend_cents": 0, "max_discount_cents": null}]`（`kind` 為 `percent_bps` 或 `fixed_cents`；`priority` 數值越小優先權越高）
- `contract_json`：`{"contract_id": "ENT-2026-088", "approved": true, "rights_identifiable": true, "payment_terms_identifiable": true, "commercial_substance": true, "collectibility_probable": true, "fixed_consideration_cents": 12000000, "variable_constrained_cents": 500000, "payable_to_customer_cents": 0, "financing_component_cents": 0, "obligations": [{"id": "SAAS", "distinct": true, "pattern": "over_time", "ssp_cents": 10800000}]}`
- `obligations_json`：`[{"id": "SAAS", "ssp_cents": 10800000, "ssp_method": "observable", "pattern": "over_time"}]`
- `scenarios_json`：`[{"amount_cents": 1000000, "prob_bps": 4500}, {"amount_cents": 500000, "prob_bps": 3500}, {"amount_cents": 0, "prob_bps": 2000}]`（`prob_bps` 加總須等於 10000）
- `rebate_tiers_json`：`[{"min_volume_cents": 5000000, "rebate_bps": 200}, {"min_volume_cents": 12000000, "rebate_bps": 450}]`
- `prev_mrr_json` / `curr_mrr_json`：`[{"customer_id": "C1", "mrr_cents": 200000}]`；`reactivated_ids_json`：`["C5"]`
- `cohort_mrr_json`：`[{"period": 0, "customers": 100, "mrr_cents": 2000000}, {"period": 1, "customers": 96, "mrr_cents": 1980000}]`

## PostgreSQL 19.0 實測結果

### 4-Worker Parallel Seq Scan 效能基準

![4-Worker Parallel Seq Scan 效能實測](docs/images/wuseniao-4worker-bench.png)

| 基準項目 | 資料筆數 | 1 Worker (ms) | 4 Workers (ms) | 加速倍數 |
|---|---:|---:|---:|---:|
| `wsn_tier_price`（階梯定價） | 50,000 | 393.917 | 87.664 | 4.49x |
| `wsn_ssp_allocate`（IFRS 15 SSP 分攤） | 50,000 | 506.582 | 120.587 | 4.20x |
| `wsn_mrr_waterfall`（訂閱制 MRR 瀑布） | 20,000 | 173.687 | 42.631 | 4.07x |

### 四擴充單一 SQL CTE 營收會計閉環

![四擴充單一 SQL CTE 營收會計閉環](docs/images/wuseniao-cte-architecture.png)

單一 SQL 查詢（`tests/cte_4ext.sql`）串接 `wuseniao #31` × `huanghoudiao #18` × `lanfuxian #28` × `shuita #19`，在 PostgreSQL 19.0 記憶體內完成從 250 席報價、促銷仲裁、IFRS 15 SSP 分攤與 Q1 營收認列、預算 PVM 差異分解、IFRS 9 應收帳款帳齡減損到 IAS 21 新台幣合併換算。

## 編譯與測試

```bash
# 單元測試（0 警告）
RUSTFLAGS="-D warnings" cargo test -p wuseniao-core -p wuseniao-cli

# 建置獨立 CLI
cargo build --release -p wuseniao-cli

# 打包 PostgreSQL 19 擴充套件
cd crates/wuseniao-pg
cargo pgrx package --pg-config /usr/lib/postgresql/19/bin/pg_config --out-dir ../../dist/pg19
```

## 授權條款

MIT License，詳見 `LICENSE`。
