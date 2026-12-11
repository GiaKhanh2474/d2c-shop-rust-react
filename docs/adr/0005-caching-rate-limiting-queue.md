# ADR-0005: Redis for cache-aside, rate limiting and the job queue

Status: Accepted (2026-12-11)

## Context
Catalog reads need p95 < 200 ms at 100 VUs (NFR-015) with cache-aside invalidated on writes (NFR-016). Login and checkout need rate limits (NFR-005). A job queue via Redis Streams is mandated.

## Decision
- **Cache-aside:** `CatalogService` reads `catalog:v{version}:{hash(query)}` from Redis; on a miss it queries Postgres and writes with a 300 s TTL. Every catalog write (product, variant, category, stock, review) runs `INCR catalog:version` after commit, which invalidates all list pages at once. Product detail uses `catalog:v{version}:product:{slug}`. If Redis is unavailable, reads go straight to Postgres.
- **Rate limit:** sliding window with a sorted set per key (`rl:login:{ip}:{email}`, `rl:checkout:{user_id}`), evaluated atomically in one Lua script (`ZREMRANGEBYSCORE`, `ZCARD`, `ZADD`, `PEXPIRE`). It returns 429 with `Retry-After`.
- **Queue:** stream `jobs:orders` with consumer group `backend`. Checkout enqueues `expire_order {order_id, due_at}`. Each replica runs a consumer that `XREADGROUP`s, waits until `due_at`, cancels the order if still PENDING, and `XACK`s. Pending entries are reclaimed with `XAUTOCLAIM` after 60 s. A 5-minute sweeper query is the fallback.

## Consequences
Redis is a soft dependency for reads and a hard dependency for login. `/health/ready` reports both DB and Redis.
