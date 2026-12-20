# Cielata library

POST /timings accepts a signed-in session, a movie or episode ID in media, runtime rounded to seconds, and action list, submit or remove. Use kind intro or outro for writes and integer start and end seconds for submit. A submission replaces the viewer's previous vote for the same segment and runtime. Responses include the leading range and vote count for each kind without author IDs. The desktop player requires two matching votes for automatic community skips. Private overrides stay on the device.

POST /room accepts a signed-in session, a random 128-bit room code, display name and an action (create, tick or leave). The server accepts timing updates only from the host account. A room can have eight viewers. The host leaving deletes the room. Stale rooms become inaccessible after two minutes and are removed on the next creation. Long sessions consume function requests, authentication traffic and database time. Monitor usage against the hosting plan's included quotas. There is no payment or subscription integration.

POST /discussion uses the same authenticated session. Channels are reviews, comments and chat. Chat requests include the episode or movie ID and playback seconds. Actions are list, post, like, unlike, report and delete. Reports hide posts for that viewer and are recorded in cielata.reactions for manual review. There is no automated moderation. The discussion-test.mjs integration test requires an isolated branch, a matching CIELATA_TEST_HOST and a direct DATABASE_URL. It uses synthetic identities and mocks session verification locally.

Run these commands from this folder with Node 24 and a signed-in Neon CLI. The parent project uses a different database. The production branch requires Neon Auth with email and password enabled. Keep the database URL server-side.

```powershell
npm ci
$env:DATABASE_URL = (neon connection-string production --project-id long-river-85510528).Replace("sslmode=require","sslmode=verify-full")
try { node migrate.mjs } finally { Remove-Item Env:DATABASE_URL }
neon functions deploy library --project-id long-river-85510528 --branch production --src index.mjs --runtime nodejs24 --wait
```

The desktop app sends the signed Neon Auth session cookie value as a bearer token. The function resolves the owner through get-session. GET / returns a snapshot and revision. PUT / accepts the same shape up to 2 MiB. Revision zero creates a library. A stale write returns 409 and requires a refresh. Deleting the auth user cascades to their library.

When changing branches, update the auth URL in index.mjs and both public endpoints in ../src/library/cloud.rs before building.

## Concurrent writes and connection recovery

Apply schema.sql before deploying index.mjs and guard.mjs, then distribute the new desktop build. The client generates a random 128-bit Idempotency-Key per action and retries a transport error or HTTP 502–504 once under /retry using the same payload and key. Keep the key private. The server checks the session on each attempt. Reuse with a different payload returns 409.

Each account's mutations take a transaction-scoped lock. Receipts commit with the change and expire logically after 24 hours. Later writes prune expired rows in batches. Replays return the original library revision or a fresh authorized view. Live presence and ordinary room heartbeats do not create receipts. Matching posts, direct messages, room creation and legacy toggle votes are coalesced for three seconds. New votes send the desired boolean state.

Run reliability-test.mjs only on a fresh disposable loopback Postgres database with DATABASE_URL set. It creates a synthetic auth schema. The desktop retry is in memory. After a restart or an uncertain result, reload before issuing another action.
## Optional analytics

Apply analytics-migration.sql on an existing Cielata database or schema.sql on a new one. Deploy metrics.mjs separately as metrics with CIELATA_ANALYTICS_PASSWORD set to at least 20 random ASCII characters. Use admin over HTTPS at /analytics on the metrics host. Close the private browser window to clear credentials. Run node analytics-test.mjs to check the routes.

POST /analytics/v2/{desktop,android,ios} accepts the previous confirmed UTC epoch day as plain text, or zero on first use. The response is the new day. No account is required. Configure the Windows preview reporting URL through the CIELATA_METRICS_URL Actions secret. The compiled app exposes this public URL, so never include credentials.

For each window count reports inside it whose previous day precedes its start. Same-day repeats only increment launches. The lifetime counter counts first reports. Estimates can be distorted by shared devices, resets, lost responses, offline use or fabricated traffic. Review host rate limits and log retention before distribution. Check the continued need for two annual cycles of aggregated trends annually. On decommission remove the aggregate tables under the service retention policy.
