# Services and configuration

The desktop build reads the following optional values when Cargo compiles the app. Leave them unset for local profiles. Values embedded in an executable are visible to its users.

| Variable | Used by | Expected value |
| --- | --- | --- |
| `CIELATA_AUTH_URL` | Desktop and backend | Your HTTPS Neon Auth base ending in `/neondb/auth`, without a trailing slash |
| `CIELATA_API_URL` | Desktop | Your HTTPS library service base with a trailing slash |
| `CIELATA_DISCORD_APP_ID` | Desktop | Numeric public application ID for optional Discord presence |
| `CIELATA_METRICS_URL` | Desktop | Public HTTPS reporting endpoint ending in `/analytics/v2/desktop`. Omit to disable analytics. |
| `CIELATA_ANALYTICS_PASSWORD` | Metrics backend only | Private dashboard password. Never embed in clients. |
| `DATABASE_URL` | Backend only | Private PostgreSQL connection string from the hosting environment |

Set both desktop service URLs to use account features. Configure the same authentication base on the backend. Rebuild the desktop app after changing these values. Keep the database URL, signing credentials and all access tokens out of desktop builds.

## What connects where

- Catalog and artwork requests can go to Cinemeta and artwork providers. Enabled add-ons can receive title or episode identifiers. Treat configured manifest links as private.
- Video can come from local files, remote hosts or peers. Peer connections expose network information to other participants.
- Optional subtitle translation sends caption text to the LibreTranslate server the viewer chooses.
- Account features use the [library API](backend/README.md) for sync, discussions, presence, shared skip timings and internet watch parties.
- Discord presence uses a local Discord desktop connection. Users control sharing from their profile.

See [Privacy](PRIVACY.txt) for choices and [Database](DATABASE.md) for backend setup.
