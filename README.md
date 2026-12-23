# Desktop Utilities (Rust)

A local-first Windows desktop suite that consolidates the original `Desktop-App-Collection` and standalone `MandatoryReminder` repositories into one Rust application.

The standalone `MandatoryReminder` archive duplicates the project already included in `Desktop-App-Collection`; this migration therefore keeps one implementation rather than carrying two copies.

## Features

| Tool | Current implementation |
|---|---|
| Battery reminder | Windows battery/AC status polling; configurable high, low, and full-charge in-app alerts |
| Break reminder | Work/rest timer with optional acknowledgement gates |
| Scheduled reminders | One-time, daily, weekly, and monthly reminders; due items stay pending until acknowledged |
| App usage limits | Tracks the focused Windows executable and warns when a daily budget is reached |
| System resource alerts | CPU, RAM, and selected-drive usage thresholds via Windows APIs |
| Internet connectivity | Background HTTP probe with latency, disconnect, restore, and slow-response alerts |
| Startup checklist | Persistent daily checklist with configurable entries |
| Sticky notes | Local notes with optional date/time alerts |
| File/folder watch | Polls configured paths for changes and stale content |
| Silent mode | Quiet-hours schedule that mutes and optionally restores the default Windows playback device |
| Activity history | Local event history, capped at 500 entries |
| Startup registration | Optional Windows sign-in launch through the current-user Run registry key |

## Platform

The intended target is **Windows 10/11 x64**. The UI is built with `eframe`/`egui`; Windows integration uses native Win32 APIs and Windows Core Audio COM interfaces. The project has non-Windows fallback implementations for features that depend on Windows, but the complete monitoring and automation feature set is Windows-specific.

## License

No license file was present in either source archive, so this migration does not assign a new license. Choose and add a license before accepting outside contributions or redistributing the source.

## Requirements

- Rust stable toolchain (install through [rustup](https://rustup.rs/)).
- Windows 10 or Windows 11 for the full feature set.
- Internet access on first build so Cargo can download crates.

## Run locally

```powershell
rustup update stable
cargo run
```

Build an optimized executable:

```powershell
cargo build --release
```

The executable is written to `target\release\desktop-utilities.exe` on Windows.

Run tests and static checks:

```powershell
cargo fmt --all -- --check
cargo test --all-targets
cargo clippy --all-targets
```

A `Cargo.lock` is not included in this first migration because Cargo was unavailable in the packaging environment. Generate and commit one on your development machine with `cargo generate-lockfile` before treating the repository as a pinned release build.

## Data and privacy

Application state is stored locally as JSON in the operating system's per-user application-data directory, resolved by the `directories` crate. On Windows this is under the current user's local application data directory. Due reminders remain pending across normal restarts and are re-queued when the app starts again. The app does not include accounts, cloud sync, telemetry, or a remote database.

The Rust build starts with its own default settings. It does **not** import settings or logs from the former .NET/WPF applications automatically; keep those old settings/data files separately if you need to reference them.

The Internet page makes HTTP requests only to the URL configured by the user (default: Microsoft connectivity test endpoint). File-watch scans read metadata for paths explicitly added by the user. App-usage monitoring reads the foreground process executable name and aggregates elapsed time locally; it does not capture window titles, keystrokes, screenshots, or document contents.

## Git identity

Run the included script from the root of the cloned repository to set the requested identity **for that repository only**:

```powershell
.\scripts\configure-git.ps1
```

On macOS/Linux shells:

```sh
sh ./scripts/configure-git.sh
```

Expected local values:

```text
user.name  = gabrielhalsya
user.email = gabrielm1603@gmail.com
```

This does not change your global Git identity. `.gitconfig.example` is a reference copy of the same values.

## Limitations and behavior notes

This is a consolidated migration, not a claim that every feature matches the original WPF behavior exactly.

- **In-app alerts only:** alerts are windows inside this app. Windows toast notifications, tray icons, forced topmost dialogs outside the app, and native sound playback are not implemented.
- **Reminder timing:** recurring scheduled reminders and note reminders retain pending state across normal restarts. Break-cycle countdowns and periodic monitoring run only while this application process is open. The app is not a Windows service and does not wake a closed or sleeping computer.
- **Battery:** battery status uses `GetSystemPowerStatus`; systems reporting no battery expose `N/A`. Battery hardware temperature is not implemented.
- **App usage:** this build warns after a configured daily limit. It does not block, close, or restrict applications. Tracking is based on foreground-process polling and can be approximate for very short focus changes.
- **System resources:** CPU, memory, and disk are implemented. Hardware temperature sensors are not included.
- **File/folder watch:** changes are detected by polling every 30 seconds, not by a native filesystem event subscription. Recursive scans are capped at 10,000 entries to prevent unbounded scans.
- **Sticky notes:** notes are managed inside the suite; they are not separate floating desktop windows.
- **Startup checklist:** it is a daily checklist shown in the app, not an automatic forced sign-in popup.
- **Audio control:** quiet-hours mute uses the default Windows playback endpoint. If that endpoint is unavailable, an error is displayed. The app attempts to restore the previous mute state during normal shutdown when configured; force-termination cannot guarantee cleanup.
- **Preferences retained for future work:** the sound and popup-on-top preferences are retained in settings for continuity but native sound and OS-level topmost behavior are not wired in this build.

## Architecture

```text
src/
  main.rs                 Native desktop entry point
  app.rs                  egui UI, application state orchestration, timers
  model.rs                Serializable settings and domain models
  platform.rs             Windows APIs, foreground process, startup, audio
  storage.rs              Local JSON persistence
  services/
    connectivity.rs       Background HTTP probe logic
    files.rs              File/folder polling and fingerprints
    scheduler.rs          Recurrence calculation and acknowledgement
    silent_mode.rs        Quiet-window calculations
    usage.rs              Foreground application usage aggregation
```

## CI

GitHub Actions runs on `windows-latest`, applies `rustfmt`, then runs tests, Clippy, and a release build. The first local build should be run on a Windows machine to validate native API integration against the actual target environment.

## Repository name

Recommended: `desktop-utilities-rust`
