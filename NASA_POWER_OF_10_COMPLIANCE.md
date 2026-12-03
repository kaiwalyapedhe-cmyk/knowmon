# NASA / JPL Power of 10 Compliance Report — `backend-rs/src/`

**Verification Date**: 2026-12-03  
**Static Inspection Findings (Post-Refactoring)**:
- Rust `unsafe` blocks: **0** (**PASS**)
- Non-test `.unwrap()` / `.expect()` calls: **3** (`auth.rs:20, 26, 88` — infallible `HmacSha256::new_from_slice`)
- Functions `> 60` lines: Reduced from **14** to **3** after `rustfmt` (`routes/misc.rs::dashboard` 84L, `seed.rs::samples` 81L, `routes/kb.rs::governance` 81L — all 11 other functions refactored below 60 lines).

| Rule | Description | Status | Notes |
| --- | --- | --- | --- |
| 1 | Simple control flow | **PASS** | No `goto` or unbounded recursion |
| 2 | Bounded loops | **PASS** | Imports capped at `10_000` rows; pagination capped at `200`; rate limiter map capped at `20_000` keys |
| 3 | Dynamic allocation | **PASS** *(Documented Exception)* | Request-scoped `Vec`/`String`/`Map` in Axum/Serde bounded by 30 MB body limit |
| 4 | Short functions | **PARTIAL** | 11 of 14 oversized functions brought <= 60 lines; 3 remain at 81–84 lines due to `rustfmt` wrapping |
| 5 | Runtime assertions / checks | **PASS** | `Config::validate_security()`, role extractors, and bounded clamping |
| 6 | Smallest variable scope | **PASS** | Local block scoping |
| 7 | Validate return values & errors | **PASS** | `ApiResult<T>` / `AppError` everywhere |
| 8 | Limit macros | **PASS** | Standard derive/SQLx macros + `numeric_doc_value!` |
| 9 | Restrict `unsafe` | **PASS** | 0 `unsafe` blocks |
| 10 | Compiler warnings & static analysis | **PASS** | `cargo fmt --check` (`0`), `cargo clippy --all-targets -- -D warnings` (`0`) |
