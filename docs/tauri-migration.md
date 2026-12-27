# Tauri 2 Migration (Windows CI verified)

## Architecture decision

### Compared options

| Option | Desktop/mobile reliability | Frontend change | Media/files | Notes |
|---|---|---|---|---|
| **A. Local loopback HTTP API (selected)** | High. Tauri webview can call `http://127.0.0.1:<port>` on desktop and mobile; same Axios/multipart/fetch semantics. | Minimal: bootstrap API base URL only (`initDesktopApi()`), keep all existing `api.get/post/...` calls and response handling. | Natural: product images/files can be served as `/storage/*` URLs; `<img src>`, uploads, downloads work unchanged. | Loopback is local-only (127.0.0.1, ephemeral port), no LAN/cloud/central server, no sync. Rust owns HTTP server lifecycle. |
| B. Tauri invoke-based Axios adapter | Good for JSON commands, but fragile for browser-native behaviors. | Medium: custom Axios adapter + request/response mapping + FormData serialization + auth/header plumbing. | Requires extra design: image URLs cannot point to Laravel/Silo; need `convertFileSrc`/asset protocol mapping, custom file-read commands, and special upload handling. | No TCP port, but more frontend/runtime edge cases (binary, caching, object URLs, print previews, future endpoints). |

**Decision:** **Option A (local loopback HTTP API inside Tauri Rust process) + Tauri invoke for bootstrap only.** 
- Rust starts a local-only HTTP server on `127.0.0.1` with an OS-assigned port, serves the existing `/api/v1/*` contract and local `/storage/*` files, backed by SQLite in app data dir.
- Frontend calls `invoke('desktop_bootstrap')` at startup to get `apiBaseUrl` (and platform). `frontend/src/lib/api.ts` keeps Axios and existing interceptors unchanged except baseURL bootstrap.
- This preserves the existing React UI/workflows and all endpoint contracts with the smallest frontend delta; it also works for image URLs and multipart uploads without rewriting feature code.
- Electron path remains intact (`window.desktop.apiUrl` still wins).

## Endpoint parity checklist (Laravel `/api/v1`)

Status: implemented, Rust-tested (23 tests), Windows CI-verified (NSIS + MSI), `n/a` for web-only routes not used by app.

- [x] POST `/login` (public) - auth + token/session, login history
- [x] POST `/logout` (auth)
- [x] GET `/me` (auth)
- [x] GET `/dashboard` (auth)
- [x] GET `/categories` (auth)
- [x] POST `/categories`
- [x] GET `/categories/{category}`
- [x] PUT/PATCH `/categories/{category}`
- [x] DELETE `/categories/{category}`
- [x] GET `/brands`
- [x] POST `/brands`
- [x] GET `/brands/{brand}`
- [x] PUT/PATCH `/brands/{brand}`
- [x] DELETE `/brands/{brand}`
- [x] GET `/units`
- [x] DELETE `/units/{unit}`
- [x] GET `/products`
- [x] POST `/products` (multipart image)
- [x] GET `/products/{product}`
- [x] PUT/PATCH `/products/{product}` (multipart image, `_method=PUT` support)
- [x] DELETE `/products/{product}`
- [x] GET `/products-barcode/{barcode}`
- [x] PATCH `/products/{product}/selling-price`
- [x] PATCH `/products/{product}/prices`
- [x] GET `/customers`
- [x] POST `/customers`
- [x] GET `/customers/{customer}`
- [x] PUT/PATCH `/customers/{customer}`
- [x] DELETE `/customers/{customer}`
- [x] GET `/customers/{customer}/statement`
- [x] POST `/customers/{customer}/payments` (repayment)
- [x] GET `/sales`
- [x] POST `/sales` (sale create, stock/credit/payment rules)
- [x] GET `/sales/{sale}`
- [x] DELETE `/sales/{sale}` (void/restore)
- [x] GET `/inventory`
- [x] GET `/stock-movements`
- [x] POST `/inventory/adjustments`
- [x] GET `/reports/summary`
- [x] GET `/users/permissions`
- [x] GET `/users`
- [x] POST `/users`
- [x] GET `/users/{user}`
- [x] PUT/PATCH `/users/{user}`
- [x] DELETE `/users/{user}`
- [x] GET `/settings/receipt`
- [x] GET `/settings`
- [x] PUT `/settings`
- [x] GET `/storage/{path}` (local media file serving; replaces Laravel public/Silo URL behavior)

## Data/storage plan

- SQLite DB: `app_data_dir()/mini-mart-pos.sqlite`.
- Migrations: SQL migrations embedded/versioned in Rust; applied transactionally on startup; schema version tracked.
- Backup: automatic timestamped backup before migrations and on-demand `backup_database` command; backups under `app_data_dir()/backups/`.
- Restore: `restore_database` command copies selected backup after integrity check; never deletes current DB without successful backup.
- Media: `app_data_dir()/media/` (product images/uploads). DB stores relative paths; API returns local `/storage/...` URLs.

## Phase 2A delivered

- Tauri 2 scaffold added under `frontend/src-tauri/` (config, Cargo, Rust main/lib, icons, capabilities).
- Frontend desktop bootstrap adapter added (`frontend/src/lib/tauri.ts`, `frontend/src/lib/api.ts`, `frontend/src/App.tsx`) with Electron fallback preserved.
- NPM scripts added: `dev:tauri`, `build:tauri`.
- No Electron files removed; existing web/Electron behavior preserved.

## Phase 2B step 1 delivered (SQLite schema, migrations, seed, backup/restore)

- `frontend/src-tauri/src/db/schema.rs`: 3 versioned migrations producing final Laravel parity schema (25 tables, indexes, FKs; dropped legacy `roles`, `role_user`, `permission_role`, `expenses`, `expense_categories`, `activity_logs`).
- `frontend/src-tauri/src/db/seed.rs`: first-launch seed matching `PermissionSeeder`, `AdminUserSeeder`, and catalog/settings/customers portion of `DemoDataSeeder`; admin `admin@gmail.com` / `asdffdsa` bcrypt hash; never overwrites existing DB.
- `frontend/src-tauri/src/db/mod.rs`: transactional startup migrations, automatic `before-migration` backup, `backup_database`, `restore_database` (integrity check + `before-restore` backup + path containment), WAL + `foreign_keys=ON`.
- `frontend/src-tauri/Cargo.toml`: added `bcrypt`.
- Rust tests: 5 passed covering table parity, idempotency, seed contents/password verification, no-overwrite on existing DB, backup/restore, and path containment.

## Phase 2B step 2 delivered (authentication and permissions)

- `frontend/src-tauri/src/api/mod.rs`: local-only loopback `tiny_http` server on `127.0.0.1:<ephemeral port>`, shared `Mutex<Connection>`, `/api/v1/*` dispatch, `/storage/*` local media serving, JSON/CORS/validation helpers, multipart form parser.
- `POST /login`, `POST /logout`, `GET /me`, `GET /users/permissions` implemented with Laravel-compatible responses: bcrypt verification (`$2y$` normalized to `$2b$`), `<id>|<64-hex>` bearer token with sha256 hash in `personal_access_tokens`, `login_histories`, `401 Unauthenticated.`, `403 This action is unauthorized.`, `422` validation errors.
- `frontend/src-tauri/src/lib.rs`: startup runs migrations/seed then starts local API; Tauri commands `desktop_bootstrap`, `backup_database`, `restore_database`.
- `frontend/src-tauri/Cargo.toml`: added `sha2`, `rand`.
- Rust tests: 9 passed (schema/seed/backup/restore + login/me/logout, disabled/bad credentials, route/permission guards, local storage traversal).

## Phase 2B step 3 delivered (categories, brands, units, products)

- `frontend/src-tauri/src/api/catalog.rs`: categories CRUD, brands CRUD, units index + delete guard, products CRUD/list/filters, `/products-barcode/{barcode}`, `/products/{id}/selling-price`, `/products/{id}/prices`.
- `POST/PUT/PATCH /products` supports JSON and multipart form (including `_method=PUT`), local product image upload under `media/products`, `/storage/...` image URLs, SKU generation, barcode conflict checks, chained unit conversion factors, base-unit opening stock/restock calculations, and `stock_movements` opening entry.
- Uses Laravel-compatible boolean casts (`is_active`, `is_purchase_unit`, `is_sale_unit`) and validation messages.
- Rust tests: 12 passed (including category CRUD + unit delete guard, product filters/conversions/barcodes/prices, multipart product create + image storage/serving). Frontend `tsc -b`, `npm run lint`, `npm run build` pass.

## Phase 2B step 4 delivered (customers, inventory)

- `frontend/src-tauri/src/api/customers_inventory.rs`: customers CRUD with `search`/`credit_status` filters and opening-balance ledgers; customer statement (summary, ledgers, due sales); repayment allocation oldest-first with overpay guard; inventory filters; stock movements list; `/inventory/adjustments` with chained unit conversion factors, stock guard, and base-unit update.
- Rust tests: 15 passed (including customer CRUD/filters, repayment allocation, inventory filters, unit conversion adjustments).

## Phase 2B step 5 delivered (sales and payments)

- `frontend/src-tauri/src/api/sales.rs`: sales index/show, `INV-YYYYMMDD-#####` invoice generation, split/credit payments with `change_amount`, base-unit stock decrement, `stock_movements` sale entry, customer due/credit ledger, void/restore with `return` movement and payment/ledger reversal.
- Rust tests: 18 passed (split payments/overpay/void, credit limit enforcement and reversal, unit conversion and stock guard).

## Phase 2B step 6 delivered (dashboard, reports, users, settings)

- `frontend/src-tauri/src/api/dashboard_reports_users_settings.rs`: dashboard stats, recent sales, best selling, 30-day sales chart; reports summary with date range, COGS/gross profit, payment breakdown, top products, daily sales, low stock, credit/collections/receivables/top debtors; users CRUD with per-user permissions and self-delete guard; settings index/receipt/update with allowed-key validation.
- Rust tests: 21 passed total across all Phase 2B endpoints.

## Phase 2C Windows CI preparation

- `frontend/index.html` and `frontend/src/index.css`: removed external Google Fonts; uses bundled/local `Pyidaungsu` font. Static offline audit of `frontend/dist` passed.
- `frontend/src-tauri/tauri.conf.json`: NSIS `currentUser` with `startMenuFolder: "Mini Mart POS"` and `webviewInstallMode: downloadBootstrapper` (`silent: true`).
- `frontend/src-tauri/src/api/mod.rs` + `lib.rs`: active API `suspend`/`resume`/`restore_database` to release the live SQLite connection before replacing the DB file on Windows.
- Added loopback-only + active-server restore test (`api::tests::loopback_only_and_http_restore_with_active_server`) and restart/upgrade/restore persistence test (`db::tests::fresh_install_restart_upgrade_and_restore_preserve_data`): 23 Rust tests passed, frontend checks/build passed.
- Added `.github/workflows/build-tauri-windows.yml` and `scripts/verify-tauri-windows.ps1` for Windows `.exe`/`.msi` build, offline bundle audit, and NSIS + MSI installer regression.

## Phase 2C Windows CI results (2026-12-26)

- Branch `tauri/windows-ci`, commit `9f31058`, workflow run `51940747758` on `windows-latest`: all steps passed.
- `cargo test --manifest-path frontend/src-tauri/Cargo.toml`: 23 passed, 0 failed.
- `npx tsc -b && npm run lint && npm run build`: passed (warnings only).
- Static offline bundle audit of `frontend/dist`: passed (no Google Fonts, Laravel API, or `localhost:8000`/`127.0.0.1:8000` URLs).
- Built `Mini Mart POS_0.1.0_x64-setup.exe` (3.27 MiB, NSIS current-user) and `Mini Mart POS_0.1.0_x64_en-US.msi` (4.47 MiB).
- Both NSIS and MSI installer regressions passed: fresh install, loopback-only listener (`127.0.0.1`), login/permissions, dashboard/reports/settings receipt, barcode lookup, category/brand/product create, multipart product image upload and `/storage/*`, split payment sale with overpay/change, sale void/stock restore, credit sale and customer repayment, SQLite DB under `%APPDATA%\com.minimart.pos`, restart/upgrade data persistence, uninstall preserving DB, reinstall preserving data, and offline simulation via unreachable proxy env.
- Release: https://github.com/minnyanhtaw/mini-mart-pos/releases/tag/tauri-win-ci-51940747758
- Assets: `Mini.Mart.POS_0.1.0_x64-setup.exe` (3,426,694 bytes), `Mini.Mart.POS_0.1.0_x64_en-US.msi` (4,689,920 bytes).

## Not completed / not claimed

- Physical disconnect (unplugged network adapter) not tested; Windows CI used unreachable proxy env + static offline bundle audit. WebView2 `downloadBootstrapper` may require internet on first install if WebView2 runtime is absent; post-install operation is local-only.
- macOS Tauri release build verified locally (`Mini Mart POS.app` + `Mini Mart POS_0.1.0_aarch64.dmg`) plus startup smoke test; no Xcode build.
- Android/iOS not built/tested (Android SDK/NDK and Xcode unavailable locally).
- Electron path remains preserved; no production cutover performed.

## Diagnostic Build (Windows Black Screen Investigation)

A diagnostic Windows build is available for investigating the black screen after login issue. It is built separately from the regular release and preserves the user's existing SQLite data.

### Diagnostic configuration

- `frontend/src-tauri/tauri.diagnostic.conf.json` — Separate Tauri config. DevTools are enabled via a `diagnostic` capability in `frontend/src-tauri/capabilities/diagnostic.json` with the `core:webview:allow-internal-toggle-devtools` permission, making `Ctrl + Shift + I` / `F12` accessible in the packaged application.
- `frontend/src-tauri/capabilities/diagnostic.json` — Diagnostic capability granting DevTools access.
- Product name: "Mini Mart POS (Diagnostic)", version `0.1.0`, identifier `com.minimart.pos.diagnostic`.
- Installs alongside the regular release (different identifier), so both can coexist.
- Note: Tauri 2 does not support `devtools` under `app.security`; the capability-based approach is used instead.

### CI artifact

- GitHub Actions workflow: `.github/workflows/diagnose-tauri-windows.yml`
- Artifact name: `mini-mart-pos-windows-diagnostic`
- Retention: 14 days
- Download: GitHub Actions → Diagnose Tauri Windows → Artifacts

### Build

On Windows, run from `frontend/`:

```powershell
npm run build:tauri:diagnostic
```

This produces:
- `Mini Mart POS (Diagnostic)_0.1.0_x64-setup.exe` (NSIS)
- `Mini Mart POS (Diagnostic)_0.1.0_x64_en-US.msi` (MSI)

Note: the MSI target requires a numeric-only pre-release version identifier, so the diagnostic version is `0.1.0` (not `0.1.0-diagnostic`).

### Persistent logging

Rust and frontend diagnostics write to:

```
%APPDATA%\com.minimart.pos\logs\app.log
```

Log categories captured:

| Category | Description |
|---|---|
| `app` | Application startup steps, shutdown |
| `api` | Local API initialization, API request/response logging (method, path, status, elapsed ms, error) |
| `sqlite` | SQLite initialization success/failure |
| `migration` | Database migration results |
| `seed` | Seed results |
| `react-error` | React Error Boundary captures with component stack |
| `window-error` | `window.onerror` captures |
| `unhandled-rejection` | Unhandled promise rejections |
| `login` | Login failures |
| `dashboard` | Dashboard load failures |
| `api-error` | Failed API requests with HTTP status codes |
| `api-contract` | Non-JSON API responses |
| `logout` | Logout API failures |
| `bootstrap` | Desktop API bootstrap failures |

Sensitive data (passwords, bearer tokens, secrets, customer PII) is never logged.

### Developer Tools

DevTools are enabled via the `diagnostic` capability (`core:webview:allow-internal-toggle-devtools`). Open with `Ctrl + Shift + I` or `F12` in the packaged diagnostic application. This is **not** enabled in the regular production release.

### Reproduction steps for black screen

1. Install the diagnostic EXE or MSI.
2. Launch Mini Mart POS Diagnostic.
3. Open DevTools (`Ctrl + Shift + I`).
4. Enter credentials and log in.
5. Observe the dashboard: does it render? Does it disappear?
6. Check DevTools Console for JavaScript errors.
7. Check DevTools Network tab for failed API requests (status codes, response bodies).
8. Check `%APPDATA%\com.minimart.pos\logs\app.log` for Rust-side logs (API startup, SQLite, migrations, request failures).
9. Record the last successful step before the black screen.

### Root cause status

Not yet identified. The diagnostic build and CI artifact are ready. Reproduce on physical Windows hardware, capture DevTools Console/Network logs and `logs/app.log`, identify the exact failing component or request, then implement a targeted fix.

