# Reporting security issues

Please email the operator listed in [Privacy](PRIVACY.txt) privately with the affected version, platform, impact and steps to reproduce using test data. Avoid public issues for sensitive reports.

Remove account details, session cookies, invite links, manifest URLs, local paths and tokens from screenshots and logs. Never send a real credential or a copy of your Data folder.

## Building and hosting

- Store service secrets in the backend environment. Only use public configuration values in desktop builds.
- Keep local profiles, exports, signing files and production database copies outside Git.
- Review provider permissions and the [service configuration](SERVICES.md) before connecting a build to a backend.
