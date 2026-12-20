# Contributing to Cielata

Start with [the Windows setup](README.md#run-on-windows). Keep changes focused and describe what a viewer will notice.

## Before opening a pull request

- Run `cargo test --locked -- --test-threads=1` and mention any skipped checks or hardware requirements.
- For UI work, try keyboard navigation, larger text, high contrast and Reduce motion. Check a narrow window and a maximized window.
- For playback work, verify captions with controls visible and hidden, pause and resume, and mini player restoration.
- For backend changes, use an isolated development database and synthetic accounts. See [Database](DATABASE.md).
- Share only redacted screenshots and logs. Follow [Security](SECURITY.md) for sensitive reports.

Include a short change summary and steps to verify the behavior.
