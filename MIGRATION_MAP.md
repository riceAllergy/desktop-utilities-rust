# Migration map

The two input archives were consolidated into one Rust application. The original standalone `MandatoryReminder` content duplicates the `MandatoryReminder` folder already included in `Desktop-App-Collection`; duplicate copies are not carried forward.

| Original project | Rust destination | Migration result |
|---|---|---|
| `MandatoryReminder` | Battery page, `platform.rs` | Battery/AC polling, configurable thresholds, in-app alerts, local settings/history |
| `BreakReminder` | Breaks page | Work/rest cycle, configurable durations, optional acknowledgement |
| `ScheduledTaskReminder` | Scheduled page, `services/scheduler.rs` | Once/daily/weekly/monthly recurrence, next-occurrence calculation, pending acknowledgement |
| `AppUsageLimitReminder` | App Limits page, `services/usage.rs` | Foreground executable aggregation and daily threshold warnings |
| `SystemResourceAlertTool` | Resources page, `platform.rs` | CPU, memory, and drive usage thresholds; temperature omitted |
| `InternetConnectivityReminder` | Internet page, `services/connectivity.rs` | Background HTTP probe, latency, disconnect/restore/slow alerts |
| `StartupChecklistReminder` | Checklist page | Editable daily checklist with automatic date reset |
| `DesktopStickyNotes` | Notes page | Local notes and one-shot date/time reminders; no floating note windows |
| `FileFolderChangeReminder` | File Watches page, `services/files.rs` | Polling-based change/staleness checks and bounded recursive scans |
| `SilentModeEnforcer` | Silent Mode page, `services/silent_mode.rs`, `platform.rs` | Daily/overnight quiet window, Windows default-endpoint mute and restore |
| Shared C# reminder library / WPF shell | Shared Rust model and single egui shell | Unified data model and navigation instead of multiple WPF executables |

## Removed from the repository

- WPF `.xaml` views and `.xaml.cs` code-behind.
- C# `.csproj` projects, `Directory.Build.props`, and `.sln` files.
- Build verification executables, DLLs, runtime files, generated build output, and `.dotnet` telemetry/cache data.
- The duplicated standalone `MandatoryReminder` source copy.

The behavior map above distinguishes implemented behavior from intentional gaps. See [README.md](README.md) for the limitations that remain in this first Rust migration.
