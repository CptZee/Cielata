# Database

Local playback and profiles work without PostgreSQL. The optional service uses PostgreSQL and Neon Auth. Its [schema](backend/schema.sql) contains table definitions. No account records or database dumps are included.

| Area | Tables in the cielata schema |
| --- | --- |
| Synced library | library |
| Discussion and reactions | posts, reactions |
| Watch parties | rooms, members |
| Social features | follows, messages, picks, votes, presence |
| Community skip data | skip_timings |
| Request deduplication | write_receipts |

## Development setup

1. Use a fresh development database with the Neon Auth user schema. Review the schema before running migrations.
2. Supply `DATABASE_URL` privately in the backend process environment. Set `CIELATA_AUTH_URL` as described in [Services](SERVICES.md).
3. In `backend`, run `npm ci` and then `node migrate.mjs` against that development database.

## Testing

Use separate, disposable databases for the integration tests. The reliability test creates synthetic authentication tables on loopback. The presence and discussion tests require a matching `CIELATA_TEST_HOST`. Set `CIELATA_AUTH_URL` to `https://auth.example.invalid/neondb/auth` for the mocked session calls. See [backend notes](backend/README.md) for details.
