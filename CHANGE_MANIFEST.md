# Change manifest

## Consolidation

- Used `Desktop-App-Collection` as the canonical source repository.
- Detected that the separate `MandatoryReminder` ZIP contains the same project/source files already included in the collection; removed the duplicate rather than maintaining two copies.
- Replaced the eleven-project WPF/.NET solution with one Rust desktop application named `desktop-utilities`.
- Retained the behavior and core settings intent of the original ten tools in a single navigation-based suite.

## New files

- `Cargo.toml` — Rust package metadata, dependencies, and release profile.
- `src/main.rs` — application entry point and native window setup.
- `src/app.rs` — consolidated UI, navigation, timers, alert lifecycle, and feature orchestration.
- `src/model.rs` — persisted settings and domain models.
- `src/platform.rs` — Windows battery, CPU, RAM, disk, foreground process, startup registration, and audio mute integrations with non-Windows fallbacks.
- `src/storage.rs` — local JSON state persistence with replace-on-write behavior on Windows.
- `src/services/connectivity.rs` — HTTP connectivity/latency probe.
- `src/services/files.rs` — bounded file/folder metadata scan and change fingerprint.
- `src/services/scheduler.rs` — recurrence evaluation, next occurrence, pending acknowledgement restoration, and unit tests.
- `src/services/silent_mode.rs` — quiet-window calculation and unit tests.
- `src/services/usage.rs` — foreground usage accounting and daily-limit warnings.
- Sticky-note pending reminders are persisted and re-queued after normal restart; duplicate alerts are keyed by reminder identity where applicable.
- `.github/workflows/ci.yml` — Windows rustfmt, test, lint, and release-build workflow.
- `scripts/configure-git.ps1`, `scripts/configure-git.sh` — repository-local author identity setup.
- `.gitconfig.example` — reference Git identity configuration.
- `.gitignore`, `.gitattributes`, `.editorconfig`, `rustfmt.toml` — repository configuration. No license was present in the input archives, so no new license has been assigned.
- `README.md`, `MIGRATION_MAP.md`, `GIT_SETUP.md`, `CHANGE_MANIFEST.md` — setup, mapping, and change documentation.

## Removed/replaced files

All C# source files, XAML views, `.csproj` files, the `.sln` solution(s), shared C# project, and generated .NET build/cache artifacts were replaced by the Rust source tree. The original standalone reminder duplicate was not copied a second time.

## Important implementation gaps

This migration does not yet provide Windows toast notifications, a system tray icon, native sound playback, OS-level topmost reminder windows, floating desktop notes, hardware temperature sensors, OS-level application blocking, native filesystem change notifications, or scheduled execution while the app is closed. App usage tracking and file/folder watch are polling-based. Full details are in `README.md`.

## Git owner identity

Configured by script at repository-local scope:

- `user.name`: `gabrielhalsya`
- `user.email`: `gabrielm1603@gmail.com`

## Validation status

- Source archive inventory and overlap check: completed.
- ZIP/package structure validation: completed after packaging.
- Local Rust compilation/tests: **not run** because `rustc`, `cargo`, and `rustfmt` are not installed in the build environment and network access is unavailable to install them.
- CI workflow: added to run formatting, tests, Clippy, and release build on `windows-latest` after push.
