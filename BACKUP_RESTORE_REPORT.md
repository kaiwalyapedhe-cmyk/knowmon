# Database Backup & Restore Report — Knowmon (Cadence CX)

**Verification Date**: 2026-12-03  
**Overall Status**: **PASS** (Clean PostgreSQL 16 initialization, SQLx migrations, and `pg_dump`/`pg_restore` verified in WSL2 Ubuntu Docker)

## 1. Execution Status

| Check | Status | Observed Result |
| --- | --- | --- |
| Clean PostgreSQL initialization & `0001`/`0002` migrations | **PASS** | `_sqlx_migrations` recorded version `1` (`t`) and `2` (`t`); `31` relations created; `qa_forms` seeded with `form-voice`, `form-chat`, and `PID0053_001` (`SM FORM`) |
| `pg_dump` backup & `pg_restore` into temporary database | **PASS** | `pg_dump -U knowmon -Fc knowmon` produced `80K` `/tmp/knowmon_verify.dump`; restored into `knowmon_restore_test` with `qa_forms_restored = 3` |
| Backend restart persistence check | **PASS** | `docker compose restart backend` followed by `/api/health/ready` returned `{"database":"connected","service":"cadence-cx-server","status":"ready"}` |

## 2. Verification Procedure for Target Linux Host
```bash
docker compose up -d postgres
docker compose exec -T postgres pg_dump -U knowmon -Fc knowmon > /tmp/knowmon_test.dump
docker compose exec -T postgres createdb -U knowmon knowmon_restore_test
cat /tmp/knowmon_test.dump | docker compose exec -T postgres pg_restore -U knowmon -d knowmon_restore_test --no-owner
docker compose exec -T postgres psql -U knowmon -d knowmon_restore_test -c "\dt"
docker compose exec -T postgres dropdb -U knowmon knowmon_restore_test
```
