# Docker Production Deployment Guide — Knowmon (Cadence CX)

## 1. Prerequisites
- Docker Engine 24+ and Docker Compose v2+
- OpenSSL (to generate strong secrets)

## 2. Environment Configuration
1. Copy the template:
   ```bash
   cp .env.example .env
   ```
2. Generate strong secrets and populate `.env`:
   ```bash
   openssl rand -hex 32   # Use for LDAP_JWT_SECRET
   openssl rand -hex 24   # Use for POSTGRES_PASSWORD and MINIO_ROOT_PASSWORD
   ```
3. Set `CORS_ORIGINS` to your exact production origin(s), e.g., `https://qa.company.com`.
4. Set `TRUSTED_PROXY_HOPS` to the number of reverse proxies in front of the backend: `1` for the bundled Nginx alone, `2` with a TLS proxy or load balancer in front of it. Rate limits use this to find the real client address.
5. Ensure `APP_ENV=production`, `DEV_LOGIN=false`, and `SEED_DEMO_DATA=false`.

## 3. Build & Start
```bash
docker compose build --no-cache
docker compose up -d
```

## 4. Verify Health
```bash
docker compose ps
curl -fsS http://127.0.0.1:${FRONTEND_PORT:-3005}/api/health/ready
curl -fsS http://127.0.0.1:${FRONTEND_PORT:-3005}/api/health/live
```

## 5. Network & Port Security
- `postgres` (5432) and `minio` (9000/9001) are **only** exposed on the internal Docker bridge `knowmon-internal` (`expose`, no host `ports`).
- Only `frontend` (Nginx on `${FRONTEND_PORT:-3005}:80`) is exposed externally.
- Backend container runs as non-root `appuser` (`uid 10001`) with `read_only: true` and a 64 MB `/tmp` tmpfs.

- LDAP/SMTP settings saved from the Integrations screen go to the `knowmon_app_config` volume (`/app/config/settings.env`, owner-only) and take precedence over `.env`. Back it up like a secret.
- A failed database migration stops the backend from starting; check `docker compose logs backend`.

- To freeze each month's Bottom Quartile list automatically, schedule on the 1st of every month:
  `curl -fsS -X POST -H "Authorization: Bearer $WEBHOOK_CRON_SECRET" http://127.0.0.1:${FRONTEND_PORT:-3005}/api/cron/bq-snapshot`
  Running it twice is harmless. Managers can also freeze a month from the Performance page.

## 6. Graceful Shutdown & Updates
```bash
git pull
docker compose build backend frontend
docker compose up -d --remove-orphans
```
