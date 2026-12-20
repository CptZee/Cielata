
# Cielata 0.4.1 Windows release checks

## Automated coverage on Windows 11 Pro for Workstations 10.0.26300

- Run `cargo test --locked --offline -- --test-threads=1`. The add-on list covers seven widths from 360 to 1800 points. Settings, empty states and long switch labels cover seven widths from 408 to 1920 points.
- Check missing and failed artwork alongside a pending thumbnail. Only the first two should render question marks. The scroll fixture exercises cache eviction and uploads.
- Run the local media fixtures serially with libmpv on PATH. Keep internet and account tests separate from the offline suite.
- Build with `./prepare-player.ps1 -Profile debug` then `./package-windows.ps1`. The latter runs a temporary extraction and reinstall check. Verify SHA256SUMS.txt and confirm that the ZIP contains only cielata.exe, libmpv-2.dll and CREDITS.txt.
- For signing later, run `./package-windows.ps1 -Thumbprint <certificate-thumbprint>` with SignTool on PATH. Verify both signatures before distribution.

## Manual release gates still open

- Test clean install, upgrade, Start menu launch and uninstall under a standard account on supported Windows versions. Verify Data survives and remove the remaining Uninstall.exe manually. Check a separate portable copy for data isolation.
- Check keyboard, controller, screen reader, high contrast, large text and reduced motion at 100%, 150% and 200% DPI. Inspect news hover, title and episode cards with unavailable images, then restore connectivity and verify recovery.
- Check fullscreen, PiP, subtitles, audio device changes, multi-monitor placement and network loss on physical hardware.
- Use disposable profiles to verify export, reset, denied add-on requests, private mode and account deletion including email verification. Verify cloud deletion independently before advertising availability.
- Review privacy wording, consent and third-party redistribution terms before publishing. Do not distribute signing material or test data.