# Performance & Scalability Benchmark Report — Knowmon (Cadence CX)

**Verification Date**: 2026-12-03  
**Overall Status**: **BLOCKED**

## 1. Execution Status

| Benchmark Target | Status | Reason |
| --- | --- | --- |
| 10,000 agents / 100,000 QA evaluations / 1,000,000 interactions | **BLOCKED** | WSL2/Docker failed on Windows build host (`HCS/0x80070569`); no PostgreSQL 16 instance available |
| 50 concurrent users (throughput, p50/p95/p99, error rate, CPU/mem) | **BLOCKED** | Requires live container stack |
| 100 concurrent users (throughput, p50/p95/p99, error rate, CPU/mem) | **BLOCKED** | Requires live container stack |

## 2. Required Infrastructure to Unblock
- Linux host (or Windows host with functioning WSL2/Hyper-V Docker Engine) with at least 4 vCPU, 8 GB RAM, Docker Compose v2, and a load generator (`k6` or `wrk`).
