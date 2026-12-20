<p align="center"><img src="assets/cielata.png" width="88" alt="Cielata logo"></p>

# Cielata

[![MIT license](https://img.shields.io/badge/License-MIT-8057D9)](LICENSE) [![Desktop build on main](https://github.com/CptZee/Cielata/actions/workflows/cielata-desktop.yml/badge.svg?branch=main&event=push)](https://github.com/CptZee/Cielata/actions/workflows/cielata-desktop.yml?query=branch%3Amain+event%3Apush) [![Latest desktop release](https://img.shields.io/github/v/release/CptZee/Cielata?label=Desktop%20release&color=2ea44f)](https://github.com/CptZee/Cielata/releases/latest) [![Windows tests](https://github.com/CptZee/Cielata/actions/workflows/windows-tests.yml/badge.svg)](https://github.com/CptZee/Cielata/actions/workflows/windows-tests.yml)

[![Windows x64](https://img.shields.io/badge/Windows-x64-0078D4)](WINDOWS-RELEASE.md) [![Download Linux x64 archive](https://img.shields.io/badge/Linux-x64-FCC624?logo=linux&logoColor=white)](https://github.com/CptZee/Cielata/releases/latest/download/Cielata-Linux-x64.tar.gz) [![Download macOS arm64 archive for Apple Silicon](https://img.shields.io/badge/macOS-arm64-555555?logo=apple&logoColor=white)](https://github.com/CptZee/Cielata/releases/latest/download/Cielata-macOS-arm64.tar.gz) [![Download SHA-256 checksums](https://img.shields.io/badge/Checksums-SHA256-267D65)](https://github.com/CptZee/Cielata/releases/latest/download/SHA256SUMS.txt)

[![Rust edition 2024](https://img.shields.io/badge/Rust-2024-CE422B)](Cargo.toml) [![egui 0.31](https://img.shields.io/badge/egui-0.31-8057D9)](Cargo.toml) [![libmpv](https://img.shields.io/badge/playback-libmpv-654399)](prepare-player.ps1) [![PostgreSQL](https://img.shields.io/badge/PostgreSQL-optional-4169E1)](DATABASE.md)

A desktop media player for movies and series. Give each viewer their own watchlist, pick up an episode where you left off, and keep watching in a mini player while you browse.

## What you can do

- **Discover** movies and series together, follow upcoming releases, and arrange the rows on Home.
- **Watch** local video or use a compatible add-on you configure. Choose audio and subtitle languages, save bookmarks, and set skip timings.
- **Make it yours** with household profiles, TV mode, larger text, high contrast and reduced motion.
- **Find a setting** in **Profile → Preferences**. Try `skip intro`, `cache`, or `audio` to filter sections as you type.

## Run on Windows

Install Rust with the MSVC toolchain and Visual Studio C++ Build Tools with a Windows SDK. From the repository root, run these commands in PowerShell.

```powershell
.\prepare-player.ps1 -Profile debug
cargo run --locked
```

The preparation script downloads a pinned Windows libmpv archive and checks its SHA-256 digest before extraction. Run `cargo test --locked -- --test-threads=1` for the desktop tests. See [Windows release checks](WINDOWS-RELEASE.md) for manual testing and packaging.

### Update and restart on Windows x64

Set `$env:CIELATA_UPDATE_REPO = 'owner/repository'` before running `./package-windows.ps1`. Use a public GitHub repository controlled by the publisher. Publish the generated `Cielata-Portable-x64.zip` under that exact name on a stable release tagged with the new Cargo version (for example `v0.4.1`). Build the replacement with the same setting for future checks.

Cielata checks the latest release in the background at startup. A runtime override or the GitHub Actions repository alone can show release links but cannot authorize installation from another repository. Update & restart requires a newer stable version and a SHA-256 digest supplied by GitHub. Choosing it closes Cielata, downloads the ZIP, checks its digest, applies the portable update and reopens the app. If the download fails, reopen Cielata manually. The digest checks integrity against the selected repository and does not authenticate the publisher independently. Protect release access accordingly.

## Your data and connections

A local profile works without a Cielata account. Settings and viewing data live in the **Data** folder beside the executable. Use a writable folder and keep it private.

This source build ships without a hosted account service or Discord application ID. Catalogs, artwork, news, add-ons and other online features may still contact third parties. Torrent playback connects to peers and can expose your IP address. Use only content you have permission to access.

Torrent playback fetches pieces around the current position and seeks. Watching the entire video can still cache the full file. Quick Resume can keep one unfinished playback cache up to 2 GiB per installation for 30 minutes. Cleanup runs every 30 seconds while the app is open. Windows also checks for abandoned playback folders on startup and retries failed deletions.

[Services and configuration](SERVICES.md) · [Database](DATABASE.md) · [Security](SECURITY.md) · [Contributing](CONTRIBUTING.md)

[Terms](TERMS.txt) · [Privacy](PRIVACY.txt) · [Community guidelines](COMMUNITY.txt) · [Credits](CREDITS.txt)

## License

Cielata is licensed under the [MIT License](LICENSE). Third-party dependencies retain their own licenses.

Created by [Aaron James Mission](https://ajmission.dev).
