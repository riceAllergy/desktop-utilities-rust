use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, NaiveDate, NaiveTime, TimeZone};
use eframe::egui;
use uuid::Uuid;

use crate::model::{
    default_checklist, AppState, AppUsageRule, ChecklistItem, HistoryEntry, Recurrence,
    ScheduledReminder, StickyNote, WatchedPath,
};
use crate::platform::{self, BatterySnapshot, ResourceSampler, ResourceSnapshot};
use crate::services::{connectivity, files, scheduler, silent_mode, usage};
use crate::storage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Battery,
    Breaks,
    Scheduled,
    AppLimits,
    Resources,
    Internet,
    Checklist,
    Notes,
    FileWatches,
    SilentMode,
    Activity,
    Settings,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Battery => "Battery reminder",
            Self::Breaks => "Break reminder",
            Self::Scheduled => "Scheduled reminders",
            Self::AppLimits => "App usage limits",
            Self::Resources => "System resources",
            Self::Internet => "Internet connectivity",
            Self::Checklist => "Startup checklist",
            Self::Notes => "Sticky notes",
            Self::FileWatches => "File & folder watches",
            Self::SilentMode => "Silent mode",
            Self::Activity => "Activity history",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Debug, Clone)]
enum AlertAction {
    None,
    Scheduled(Uuid, DateTime<Local>),
    BreakStarted,
    BreakFinished,
    Note(Uuid),
}

#[derive(Debug, Clone)]
struct UiAlert {
    category: String,
    title: String,
    message: String,
    action: AlertAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BreakPhase {
    Idle,
    Working,
    Resting,
}

struct BreakCycle {
    phase: BreakPhase,
    deadline: Option<Instant>,
}

impl Default for BreakCycle {
    fn default() -> Self {
        Self { phase: BreakPhase::Idle, deadline: None }
    }
}

pub struct DesktopUtilitiesApp {
    state: AppState,
    page: Page,
    state_path: std::path::PathBuf,
    dirty: bool,
    status_message: Option<String>,
    draft_reminder_title: String,
    draft_reminder_message: String,
    draft_reminder_date: String,
    draft_reminder_time: String,
    draft_recurrence: Recurrence,
    draft_checklist_item: String,
    draft_note_title: String,
    draft_note_body: String,
    draft_note_reminder: String,
    draft_watch_path: String,
    draft_watch_stale_hours: u64,
    draft_watch_recursive: bool,
    draft_watch_notify: bool,
    draft_usage_executable: String,
    draft_usage_limit_minutes: u32,
    battery_snapshot: Option<BatterySnapshot>,
    battery_armed_high: bool,
    battery_armed_low: bool,
    battery_armed_full: bool,
    last_battery_check: Instant,
    last_resource_check: Instant,
    resource_sampler: ResourceSampler,
    resource_snapshot: Option<ResourceSnapshot>,
    resource_armed_cpu: bool,
    resource_armed_ram: bool,
    resource_armed_disk: bool,
    connectivity_tx: Sender<connectivity::ConnectivityResult>,
    connectivity_rx: Receiver<connectivity::ConnectivityResult>,
    connectivity_running: bool,
    connectivity_next_probe: Instant,
    connectivity_reachable: Option<bool>,
    connectivity_latency_ms: Option<u128>,
    connectivity_detail: String,
    usage_last_tick: Instant,
    last_scheduled_check: Instant,
    foreground_executable: Option<String>,
    break_cycle: BreakCycle,
    last_file_scan: Instant,
    last_silent_scan: Instant,
    muted_by_app: bool,
    previous_mute_state: Option<bool>,
    alerts: Vec<UiAlert>,
    active_alert: Option<UiAlert>,
}

impl DesktopUtilitiesApp {
    pub fn new(_creation_context: &eframe::CreationContext<'_>) -> Self {
        let (state, state_path, load_warning) = storage::load_state();
        let (connectivity_tx, connectivity_rx) = mpsc::channel();
        let now = Instant::now();
        let mut app = Self {
            state,
            page: Page::Overview,
            state_path,
            dirty: false,
            status_message: load_warning,
            draft_reminder_title: String::new(),
            draft_reminder_message: String::new(),
            draft_reminder_date: Local::now().format("%Y-%m-%d").to_string(),
            draft_reminder_time: Local::now().format("%H:%M").to_string(),
            draft_recurrence: Recurrence::Once,
            draft_checklist_item: String::new(),
            draft_note_title: String::new(),
            draft_note_body: String::new(),
            draft_note_reminder: String::new(),
            draft_watch_path: String::new(),
            draft_watch_stale_hours: 24,
            draft_watch_recursive: true,
            draft_watch_notify: false,
            draft_usage_executable: String::new(),
            draft_usage_limit_minutes: 120,
            battery_snapshot: None,
            battery_armed_high: true,
            battery_armed_low: true,
            battery_armed_full: true,
            last_battery_check: now - Duration::from_secs(3600),
            last_resource_check: now - Duration::from_secs(3600),
            resource_sampler: ResourceSampler::default(),
            resource_snapshot: None,
            resource_armed_cpu: true,
            resource_armed_ram: true,
            resource_armed_disk: true,
            connectivity_tx,
            connectivity_rx,
            connectivity_running: false,
            connectivity_next_probe: now,
            connectivity_reachable: None,
            connectivity_latency_ms: None,
            connectivity_detail: "Waiting for the first connection check.".to_owned(),
            usage_last_tick: now,
            last_scheduled_check: now - Duration::from_secs(3600),
            foreground_executable: None,
            break_cycle: BreakCycle::default(),
            last_file_scan: now - Duration::from_secs(3600),
            last_silent_scan: now - Duration::from_secs(3600),
            muted_by_app: false,
            previous_mute_state: None,
            alerts: Vec::new(),
            active_alert: None,
        };
        app.state.settings.battery.sanitize();
        if app.state.checklist_date != Some(Local::now().date_naive()) {
            app.state.checklist = default_checklist();
            app.state.checklist_date = Some(Local::now().date_naive());
            app.dirty = true;
        }
        app
    }

    fn mark_dirty(&mut self) { self.dirty = true; }

    fn persist_if_dirty(&mut self) {
        if self.dirty {
            match storage::save_state(&self.state, &self.state_path) {
                Ok(()) => self.dirty = false,
                Err(error) => self.status_message = Some(format!("Could not save settings: {error}")),
            }
        }
    }

    fn add_history(&mut self, category: &str, event: &str, details: impl Into<String>) {
        self.state.history.insert(0, HistoryEntry {
            timestamp: Local::now(),
            category: category.to_owned(),
            event: event.to_owned(),
            details: details.into(),
        });
        self.state.history.truncate(500);
        self.mark_dirty();
    }

    fn queue_alert(&mut self, alert: UiAlert) {
        let duplicate = self.alerts.iter().any(|item| same_alert(item, &alert))
            || self.active_alert.as_ref().map(|item| same_alert(item, &alert)).unwrap_or(false);
        if !duplicate { self.alerts.push(alert); }
    }

    fn tick(&mut self, context: &egui::Context) {
        let now = Instant::now();
        let today = Local::now().date_naive();
        if self.state.checklist_date != Some(today) {
            self.state.checklist = default_checklist();
            self.state.checklist_date = Some(today);
            self.add_history("Checklist", "Reset", "Daily checklist reset for the new date.");
        }

        let battery_interval = self.state.settings.battery.interval_seconds.clamp(10, 3600);
        if now.duration_since(self.last_battery_check).as_secs() >= battery_interval {
            self.last_battery_check = now;
            self.sample_battery();
        }

        let resource_interval = self.state.settings.resources.sample_interval_seconds.clamp(5, 3600);
        if self.state.settings.resources.enabled && now.duration_since(self.last_resource_check).as_secs() >= resource_interval {
            self.last_resource_check = now;
            self.sample_resources();
        }

        if self.state.settings.connectivity.enabled && now >= self.connectivity_next_probe && !self.connectivity_running {
            self.start_connectivity_probe();
        }
        self.receive_connectivity_result();
        let reminder_interval = self.state.settings.scheduled.check_interval_seconds.clamp(5, 3600);
        if now.duration_since(self.last_scheduled_check).as_secs() >= reminder_interval {
            self.last_scheduled_check = now;
            self.evaluate_scheduled_reminders();
            self.evaluate_note_reminders();
        }
        self.update_break_cycle();
        self.update_usage_tracking();

        if now.duration_since(self.last_file_scan).as_secs() >= 30 {
            self.last_file_scan = now;
            self.scan_watched_paths();
        }
        if now.duration_since(self.last_silent_scan).as_secs() >= 5 {
            self.last_silent_scan = now;
            self.update_silent_mode();
        }

        if self.active_alert.is_none() && !self.alerts.is_empty() {
            self.active_alert = Some(self.alerts.remove(0));
        }
        self.persist_if_dirty();
        context.request_repaint_after(Duration::from_millis(400));
    }

    fn sample_battery(&mut self) {
        let Some(snapshot) = platform::battery_snapshot() else {
            self.battery_snapshot = None;
            return;
        };
        if !snapshot.available {
            self.battery_snapshot = Some(snapshot);
            return;
        }
        let previous = self.battery_snapshot.clone();
        self.battery_snapshot = Some(snapshot.clone());

        if let Some(previous) = previous {
            if previous.percent != snapshot.percent || previous.on_external_power != snapshot.on_external_power {
                self.add_history("Battery", "Status changed", format!("Battery {}% · {}", snapshot.percent, power_text(snapshot.on_external_power)));
            }
        } else {
            self.add_history("Battery", "Monitoring started", format!("Battery {}% · {}", snapshot.percent, power_text(snapshot.on_external_power)));
        }

        let settings = self.state.settings.battery.clone();
        if snapshot.on_external_power == Some(true) {
            if !settings.full_enabled { self.battery_armed_full = true; }
            if !settings.high_enabled { self.battery_armed_high = true; }
            if settings.full_enabled && snapshot.percent >= 100 && self.battery_armed_full {
                self.battery_armed_full = false;
                self.battery_armed_high = false;
                if settings.popup_enabled {
                    self.queue_alert(UiAlert {
                        category: "Battery".into(), title: "Battery fully charged".into(),
                        message: "Battery reached 100%. You can unplug the charger now.".into(), action: AlertAction::None,
                    });
                }
                self.add_history("Battery", "Alert", "Battery reached 100% while connected to external power.");
            } else if snapshot.percent < 100 {
                self.battery_armed_full = true;
            }

            if settings.high_enabled && snapshot.percent >= settings.high_percent && self.battery_armed_high {
                self.battery_armed_high = false;
                if settings.popup_enabled {
                    self.queue_alert(UiAlert {
                        category: "Battery".into(), title: "Charge target reached".into(),
                        message: format!("Battery reached {}%. Consider unplugging soon.", settings.high_percent), action: AlertAction::None,
                    });
                }
                self.add_history("Battery", "Alert", format!("High charge threshold {}% reached.", settings.high_percent));
            } else if snapshot.percent < settings.high_percent {
                self.battery_armed_high = true;
            }
            self.battery_armed_low = true;
        } else if snapshot.on_external_power == Some(false) {
            self.battery_armed_full = true;
            self.battery_armed_high = true;
            if !settings.low_enabled { self.battery_armed_low = true; }
            if settings.low_enabled && snapshot.percent <= settings.low_percent && self.battery_armed_low {
                self.battery_armed_low = false;
                if settings.popup_enabled {
                    self.queue_alert(UiAlert {
                        category: "Battery".into(), title: "Battery running low".into(),
                        message: format!("Battery dropped to {}% or lower. Connect the charger soon.", settings.low_percent), action: AlertAction::None,
                    });
                }
                self.add_history("Battery", "Alert", format!("Low battery threshold {}% reached.", settings.low_percent));
            } else if snapshot.percent > settings.low_percent {
                self.battery_armed_low = true;
            }
        }
    }

    fn sample_resources(&mut self) {
        let drive = self.state.settings.resources.drive_root.clone();
        let snapshot = self.resource_sampler.sample(&drive);
        let settings = self.state.settings.resources.clone();
        if let Some(cpu) = snapshot.cpu_percent {
            if settings.monitor_cpu && cpu >= settings.cpu_threshold && self.resource_armed_cpu {
                self.resource_armed_cpu = false;
                self.queue_alert(UiAlert {
                    category: "Resources".into(), title: "High CPU usage".into(),
                    message: format!("CPU usage is {:.0}%, above the {:.0}% threshold.", cpu, settings.cpu_threshold), action: AlertAction::None,
                });
                self.add_history("Resources", "Alert", format!("CPU usage {:.0}%.", cpu));
            } else if cpu < settings.cpu_threshold { self.resource_armed_cpu = true; }
        }
        if let Some(ram) = snapshot.memory_percent {
            if settings.monitor_ram && ram >= settings.ram_threshold && self.resource_armed_ram {
                self.resource_armed_ram = false;
                self.queue_alert(UiAlert {
                    category: "Resources".into(), title: "High memory usage".into(),
                    message: format!("Memory usage is {:.0}%, above the {:.0}% threshold.", ram, settings.ram_threshold), action: AlertAction::None,
                });
                self.add_history("Resources", "Alert", format!("Memory usage {:.0}%.", ram));
            } else if ram < settings.ram_threshold { self.resource_armed_ram = true; }
        }
        if let Some(disk) = snapshot.disk_used_percent {
            if settings.monitor_disk && disk >= settings.disk_threshold && self.resource_armed_disk {
                self.resource_armed_disk = false;
                self.queue_alert(UiAlert {
                    category: "Resources".into(), title: "Disk space running low".into(),
                    message: format!("{} is {:.0}% used; {:.1} GB free.", snapshot.drive, disk, snapshot.disk_free_gb.unwrap_or(0.0)), action: AlertAction::None,
                });
                self.add_history("Resources", "Alert", format!("Disk usage {:.0}% on {}.", disk, snapshot.drive));
            } else if disk < settings.disk_threshold { self.resource_armed_disk = true; }
        }
        self.resource_snapshot = Some(snapshot);
    }

    fn start_connectivity_probe(&mut self) {
        let url = self.state.settings.connectivity.probe_url.trim().to_owned();
        if url.is_empty() {
            self.connectivity_detail = "Enter a valid probe URL.".to_owned();
            self.connectivity_next_probe = Instant::now() + Duration::from_secs(5);
            return;
        }
        let timeout = self.state.settings.connectivity.timeout_seconds;
        let sender = self.connectivity_tx.clone();
        self.connectivity_running = true;
        self.connectivity_next_probe = Instant::now() + Duration::from_secs(self.state.settings.connectivity.interval_seconds.clamp(5, 3600));
        std::thread::spawn(move || {
            let result = connectivity::probe(&url, timeout);
            let _ = sender.send(result);
        });
    }

    fn receive_connectivity_result(&mut self) {
        while let Ok(result) = self.connectivity_rx.try_recv() {
            self.connectivity_running = false;
            let previous = self.connectivity_reachable;
            self.connectivity_reachable = Some(result.reachable);
            self.connectivity_latency_ms = result.latency_ms;
            self.connectivity_detail = result.details.clone();
            let settings = self.state.settings.connectivity.clone();
            let is_slow = result.reachable && result.latency_ms.map(|value| value >= settings.slow_threshold_ms as u128).unwrap_or(false);
            if !result.reachable && previous != Some(false) {
                self.add_history("Internet", "Disconnected", result.details.clone());
                if settings.notify_disconnect {
                    self.queue_alert(UiAlert { category: "Internet".into(), title: "Internet disconnected".into(),
                        message: "The configured probe could not be reached. Check your network connection.".into(), action: AlertAction::None });
                }
            } else if result.reachable && previous == Some(false) {
                self.add_history("Internet", "Restored", format!("Connection restored in {} ms.", result.latency_ms.unwrap_or_default()));
                if settings.notify_restore {
                    self.queue_alert(UiAlert { category: "Internet".into(), title: "Internet restored".into(),
                        message: format!("The probe is reachable again ({} ms).", result.latency_ms.unwrap_or_default()), action: AlertAction::None });
                }
            } else if is_slow {
                self.add_history("Internet", "Slow", format!("Probe latency {} ms.", result.latency_ms.unwrap_or_default()));
                if settings.notify_slow {
                    self.queue_alert(UiAlert { category: "Internet".into(), title: "Slow connection detected".into(),
                        message: format!("Probe latency reached {} ms.", result.latency_ms.unwrap_or_default()), action: AlertAction::None });
                }
            } else if previous.is_none() {
                self.add_history("Internet", "Monitoring started", result.details.clone());
            }
            self.mark_dirty();
        }
    }

    fn evaluate_scheduled_reminders(&mut self) {
        let now = Local::now();
        let mut due_items = Vec::new();
        for reminder in &mut self.state.reminders {
            let was_pending = reminder.pending_occurrence.is_some();
            let evaluation = scheduler::evaluate(reminder, now);
            if let Some(occurrence) = evaluation.due {
                if !was_pending { reminder.pending_occurrence = Some(occurrence); }
                due_items.push((reminder.id, reminder.title.clone(), reminder.message.clone(), occurrence, !was_pending));
            }
        }
        for (id, title, message, occurrence, newly_pending) in due_items {
            self.queue_alert(UiAlert {
                category: "Scheduled reminder".into(),
                title: title.clone(),
                message: if message.trim().is_empty() { "A scheduled reminder is due. Acknowledge it to clear the alert.".into() } else { message },
                action: AlertAction::Scheduled(id, occurrence),
            });
            if newly_pending {
                self.add_history("Scheduled reminder", "Due", format!("Reminder {} is waiting for acknowledgement.", title));
            }
        }
    }

    fn evaluate_note_reminders(&mut self) {
        let now = Local::now();
        let mut due = Vec::new();
        for note in &mut self.state.notes {
            let was_pending = note.reminder_pending;
            let is_due = note.remind_at.map(|value| value <= now).unwrap_or(false);
            if was_pending || is_due {
                note.reminder_pending = true;
                due.push((note.id, note.title.clone(), note.body.clone(), !was_pending));
            }
        }
        for (id, title, body, newly_pending) in due {
            self.queue_alert(UiAlert {
                category: "Sticky note".into(),
                title: if title.trim().is_empty() { "Note reminder".into() } else { title.clone() },
                message: if body.trim().is_empty() { "A note reminder is due.".into() } else { body },
                action: AlertAction::Note(id),
            });
            if newly_pending { self.add_history("Sticky notes", "Reminder due", title); }
        }
    }

    fn update_break_cycle(&mut self) {
        if !self.state.settings.breaks.reminder_enabled { return; }
        let Some(deadline) = self.break_cycle.deadline else { return; };
        if Instant::now() < deadline { return; }
        self.break_cycle.deadline = None;
        match self.break_cycle.phase {
            BreakPhase::Working => {
                self.break_cycle.phase = BreakPhase::Resting;
                if self.state.settings.breaks.require_acknowledgement {
                    self.queue_alert(UiAlert { category: "Break reminder".into(), title: "Time to take a break".into(),
                        message: format!("You have worked for {} minutes. Acknowledge to start your {} minute break.", self.state.settings.breaks.work_minutes, self.state.settings.breaks.break_minutes),
                        action: AlertAction::BreakStarted });
                } else {
                    self.break_cycle.deadline = Some(Instant::now() + Duration::from_secs(u64::from(self.state.settings.breaks.break_minutes.max(1)) * 60));
                    self.queue_alert(UiAlert { category: "Break reminder".into(), title: "Time to take a break".into(),
                        message: "Your break timer has started automatically.".into(), action: AlertAction::None });
                }
                self.add_history("Break reminder", "Work interval completed", "Break interval started.");
            }
            BreakPhase::Resting => {
                if self.state.settings.breaks.require_acknowledgement {
                    self.queue_alert(UiAlert { category: "Break reminder".into(), title: "Break completed".into(),
                        message: "Your break interval has finished. Acknowledge to begin another work session.".into(),
                        action: AlertAction::BreakFinished });
                } else {
                    self.break_cycle.phase = BreakPhase::Working;
                    self.break_cycle.deadline = Some(Instant::now() + Duration::from_secs(u64::from(self.state.settings.breaks.work_minutes.max(1)) * 60));
                }
                self.add_history("Break reminder", "Break interval completed", "Break interval completed.");
            }
            BreakPhase::Idle => {}
        }
    }

    fn update_usage_tracking(&mut self) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.usage_last_tick).as_secs().min(5);
        if elapsed == 0 { return; }
        self.usage_last_tick = now;
        let current = platform::foreground_executable();
        self.foreground_executable = current.clone();
        if let Some(executable) = current {
            usage::record_foreground_usage(&mut self.state.usage_sessions, &executable, elapsed, Local::now().date_naive());
            let sessions = self.state.usage_sessions.clone();
            let mut newly_exceeded = Vec::new();
            for rule in &mut self.state.usage_rules {
                if rule.enabled && rule.executable.eq_ignore_ascii_case(&executable) && usage::mark_rule_warning(rule, &sessions) {
                    newly_exceeded.push((rule.executable.clone(), rule.daily_limit_minutes));
                }
            }
            for (name, limit) in newly_exceeded {
                self.queue_alert(UiAlert { category: "App usage".into(), title: "App usage limit reached".into(),
                    message: format!("{name} reached its daily limit of {limit} minutes."), action: AlertAction::None });
                self.add_history("App usage", "Limit reached", format!("{name} exceeded {limit} minutes."));
            }
            self.mark_dirty();
        }
    }

    fn scan_watched_paths(&mut self) {
        let mut events = Vec::new();
        let today = Local::now().date_naive();
        for watched in &mut self.state.watched_paths {
            match files::inspect_path(&watched.path, watched.include_subdirectories) {
                Ok(snapshot) => {
                    watched.last_error = None;
                    if let Some(previous) = &watched.last_fingerprint {
                        if previous != &snapshot.fingerprint && watched.notify_on_change {
                            events.push(("Changed".to_owned(), watched.path.clone(), format!("{} entries detected after the change.", snapshot.entries)));
                        }
                    }
                    watched.last_fingerprint = Some(snapshot.fingerprint);
                    watched.last_modified = snapshot.latest_modified;
                    if let Some(last_modified) = snapshot.latest_modified {
                        let stale_after = chrono::Duration::hours(watched.stale_after_hours as i64);
                        if Local::now() - last_modified > stale_after && watched.last_stale_alert != Some(today) {
                            watched.last_stale_alert = Some(today);
                            events.push(("Stale".to_owned(), watched.path.clone(), format!("No update for more than {} hours.", watched.stale_after_hours)));
                        } else if Local::now() - last_modified <= stale_after {
                            watched.last_stale_alert = None;
                        }
                    }
                }
                Err(error) => {
                    if watched.last_error.as_ref() != Some(&error) {
                        events.push(("Unavailable".to_owned(), watched.path.clone(), error.clone()));
                    }
                    watched.last_error = Some(error);
                }
            }
        }
        for (event, path, details) in events {
            self.add_history("File watch", &event, format!("{path}: {details}"));
            self.queue_alert(UiAlert { category: "File watch".into(), title: format!("File watch: {event}"),
                message: format!("{path}\n{details}"), action: AlertAction::None });
        }
    }

    fn update_silent_mode(&mut self) {
        let settings = self.state.settings.silent_mode.clone();
        if !settings.enabled {
            if self.muted_by_app {
                if settings.restore_previous_mute_state {
                    if let Some(previous) = self.previous_mute_state { let _ = platform::set_system_mute(previous); }
                }
                self.muted_by_app = false;
                self.previous_mute_state = None;
            }
            return;
        }
        let (Some(start), Some(end)) = (silent_mode::parse_time(&settings.start_time), silent_mode::parse_time(&settings.end_time)) else {
            self.status_message = Some("Silent mode times must use HH:MM format.".to_owned());
            return;
        };
        let should_mute = silent_mode::is_inside_quiet_window(Local::now().time(), start, end);
        if should_mute && !self.muted_by_app {
            match platform::system_is_muted() {
                Ok(previous) => {
                    self.previous_mute_state = Some(previous);
                    if !previous {
                        match platform::set_system_mute(true) {
                            Ok(()) => {
                                self.muted_by_app = true;
                                self.add_history("Silent mode", "Muted", "Quiet hours started; system output muted.");
                            }
                            Err(error) => self.status_message = Some(error),
                        }
                    } else {
                        self.muted_by_app = true;
                        self.add_history("Silent mode", "Already muted", "Quiet hours started; output was already muted.");
                    }
                }
                Err(error) => self.status_message = Some(error),
            }
        } else if !should_mute && self.muted_by_app {
            if settings.restore_previous_mute_state {
                if let Some(previous) = self.previous_mute_state {
                    if let Err(error) = platform::set_system_mute(previous) { self.status_message = Some(error); }
                }
            }
            self.muted_by_app = false;
            self.previous_mute_state = None;
            self.add_history("Silent mode", "Quiet hours ended", "Quiet hours ended; previous mute state restored when configured.");
        }
    }

    fn acknowledge_active_alert(&mut self) {
        let Some(alert) = self.active_alert.take() else { return; };
        match alert.action {
            AlertAction::Scheduled(id, occurrence) => {
                let title = self.state.reminders.iter_mut().find(|item| item.id == id).map(|reminder| {
                    scheduler::acknowledge(reminder, occurrence);
                    reminder.title.clone()
                });
                if let Some(title) = title { self.add_history("Scheduled reminder", "Acknowledged", title); }
            }
            AlertAction::BreakStarted => {
                self.break_cycle.deadline = Some(Instant::now() + Duration::from_secs(u64::from(self.state.settings.breaks.break_minutes.max(1)) * 60));
                self.break_cycle.phase = BreakPhase::Resting;
                self.add_history("Break reminder", "Break started", "Break timer started after acknowledgement.");
            }
            AlertAction::BreakFinished => {
                self.break_cycle.phase = BreakPhase::Idle;
                self.break_cycle.deadline = None;
                self.add_history("Break reminder", "Cycle completed", "Ready for the next work session.");
            }
            AlertAction::Note(id) => {
                if let Some(note) = self.state.notes.iter_mut().find(|item| item.id == id) {
                    note.remind_at = None;
                    note.reminder_pending = false;
                }
                self.add_history("Sticky notes", "Reminder acknowledged", "Note alert acknowledged.");
            }
            AlertAction::None => {}
        }
        self.mark_dirty();
    }

    fn start_connectivity_now(&mut self) {
        self.connectivity_next_probe = Instant::now();
        if !self.connectivity_running { self.start_connectivity_probe(); }
    }

    fn draw_sidebar(&mut self, context: &egui::Context) {
        egui::SidePanel::left("navigation")
            .resizable(false)
            .exact_width(230.0)
            .frame(egui::Frame::new().fill(egui::Color32::from_rgb(18, 27, 39)))
            .show(context, |ui| {
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("DU").size(22.0).strong().color(egui::Color32::from_rgb(115, 209, 190)));
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("DESKTOP UTILITIES").strong().color(egui::Color32::WHITE));
                        ui.label(egui::RichText::new("Rust edition").small().color(egui::Color32::from_rgb(160, 174, 190)));
                    });
                });
                ui.add_space(18.0);
                ui.separator();
                ui.add_space(8.0);
                self.nav_button(ui, Page::Overview);
                ui.add_space(8.0);
                ui.label(egui::RichText::new("MONITORING").small().strong().color(egui::Color32::from_rgb(119, 141, 162)));
                self.nav_button(ui, Page::Battery);
                self.nav_button(ui, Page::AppLimits);
                self.nav_button(ui, Page::Resources);
                self.nav_button(ui, Page::Internet);
                ui.add_space(10.0);
                ui.label(egui::RichText::new("REMINDERS & NOTES").small().strong().color(egui::Color32::from_rgb(119, 141, 162)));
                self.nav_button(ui, Page::Breaks);
                self.nav_button(ui, Page::Scheduled);
                self.nav_button(ui, Page::Checklist);
                self.nav_button(ui, Page::Notes);
                ui.add_space(10.0);
                ui.label(egui::RichText::new("AUTOMATION").small().strong().color(egui::Color32::from_rgb(119, 141, 162)));
                self.nav_button(ui, Page::FileWatches);
                self.nav_button(ui, Page::SilentMode);
                ui.add_space(10.0);
                self.nav_button(ui, Page::Activity);
                self.nav_button(ui, Page::Settings);
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new("Built with Rust · Local-first").small().color(egui::Color32::from_rgb(119, 141, 162)));
                });
            });
    }

    fn nav_button(&mut self, ui: &mut egui::Ui, page: Page) {
        let selected = self.page == page;
        let text = egui::RichText::new(page.title()).color(if selected { egui::Color32::WHITE } else { egui::Color32::from_rgb(198, 207, 218) });
        let button = egui::Button::new(text).fill(if selected { egui::Color32::from_rgb(38, 75, 84) } else { egui::Color32::TRANSPARENT });
        if ui.add_sized([ui.available_width(), 32.0], button).clicked() { self.page = page; }
    }

    fn draw_page(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.page.title());
        ui.add_space(10.0);
        match self.page {
            Page::Overview => self.draw_overview(ui),
            Page::Battery => self.draw_battery(ui),
            Page::Breaks => self.draw_breaks(ui),
            Page::Scheduled => self.draw_scheduled(ui),
            Page::AppLimits => self.draw_app_limits(ui),
            Page::Resources => self.draw_resources(ui),
            Page::Internet => self.draw_internet(ui),
            Page::Checklist => self.draw_checklist(ui),
            Page::Notes => self.draw_notes(ui),
            Page::FileWatches => self.draw_file_watches(ui),
            Page::SilentMode => self.draw_silent_mode(ui),
            Page::Activity => self.draw_activity(ui),
            Page::Settings => self.draw_settings(ui),
        }
    }

    fn draw_overview(&mut self, ui: &mut egui::Ui) {
        ui.label("A single home for the original reminder and monitoring tools. Your settings and local history are stored on this device.");
        ui.add_space(14.0);
        egui::Grid::new("overview_grid").num_columns(2).spacing([14.0, 14.0]).show(ui, |ui| {
            self.metric_card(ui, "Battery", self.battery_snapshot.as_ref().filter(|value| value.available).map(|value| format!("{}%", value.percent)).unwrap_or_else(|| "Unavailable".into()),
                self.battery_snapshot.as_ref().map(|value| power_text(value.on_external_power)).unwrap_or_else(|| "Windows battery status".into()));
            self.metric_card(ui, "Internet", self.connectivity_reachable.map(|value| if value { "Online" } else { "Offline" }.to_owned()).unwrap_or_else(|| "Checking".into()),
                self.connectivity_latency_ms.map(|value| format!("{value} ms probe")).unwrap_or_else(|| self.connectivity_detail.clone()));
            ui.end_row();
            let resource_text = self.resource_snapshot.as_ref().map(|value| format!("CPU {} · RAM {}", format_percent(value.cpu_percent), format_percent(value.memory_percent))).unwrap_or_else(|| "Sampling".into());
            self.metric_card(ui, "System resources", resource_text, "CPU, RAM, and selected disk threshold monitoring");
            let due_count = self.state.reminders.iter().filter(|item| item.pending_occurrence.is_some()).count();
            self.metric_card(ui, "Scheduled reminders", format!("{} enabled · {} due", self.state.reminders.iter().filter(|item| item.enabled).count(), due_count), "Once, daily, weekly, and monthly schedules");
            ui.end_row();
            let complete = self.state.checklist.iter().filter(|item| item.completed).count();
            self.metric_card(ui, "Startup checklist", format!("{complete}/{} completed", self.state.checklist.len()), "A local daily checklist");
            self.metric_card(ui, "Sticky notes", self.state.notes.len().to_string(), "Notes and optional timed alerts");
            ui.end_row();
        });
        ui.add_space(14.0);
        ui.group(|ui| {
            ui.label(egui::RichText::new("Quick actions").strong());
            ui.horizontal_wrapped(|ui| {
                if ui.button("Check internet now").clicked() { self.start_connectivity_now(); }
                if ui.button("Refresh battery").clicked() { self.last_battery_check = Instant::now() - Duration::from_secs(3600); }
                if ui.button("Open scheduled reminders").clicked() { self.page = Page::Scheduled; }
                if ui.button("Open activity").clicked() { self.page = Page::Activity; }
            });
        });
        if let Some(message) = &self.status_message {
            ui.add_space(8.0);
            ui.colored_label(egui::Color32::from_rgb(205, 132, 67), message);
        }
    }

    fn metric_card(&self, ui: &mut egui::Ui, title: &str, value: String, detail: &str) {
        ui.group(|ui| {
            ui.set_min_width(360.0);
            ui.label(egui::RichText::new(title).strong().color(egui::Color32::from_rgb(111, 130, 149)));
            ui.add_space(4.0);
            ui.label(egui::RichText::new(value).size(21.0).strong());
            ui.label(egui::RichText::new(detail).small().color(egui::Color32::GRAY));
        });
    }

    fn draw_battery(&mut self, ui: &mut egui::Ui) {
        let snapshot = self.battery_snapshot.clone();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(snapshot.as_ref().filter(|value| value.available).map(|value| format!("{}%", value.percent)).unwrap_or_else(|| "N/A".into())).size(36.0).strong());
                ui.label(snapshot.as_ref().map(|value| power_text(value.on_external_power)).unwrap_or_else(|| "Battery status unavailable (Windows required)".into()));
            });
            if ui.button("Refresh now").clicked() { self.last_battery_check = Instant::now() - Duration::from_secs(3600); }
            if ui.button("Test alert").clicked() {
                self.queue_alert(UiAlert { category: "Battery test".into(), title: "Battery reminder preview".into(), message: "This is a test notification from Desktop Utilities.".into(), action: AlertAction::None });
            }
        });
        ui.separator();
        let settings = &mut self.state.settings.battery;
        let mut changed = false;
        changed |= ui.checkbox(&mut settings.high_enabled, "Notify while charging at threshold").changed();
        changed |= ui.add(egui::Slider::new(&mut settings.high_percent, 2..=99).text("High threshold (%)")).changed();
        changed |= ui.checkbox(&mut settings.low_enabled, "Notify while running on battery").changed();
        changed |= ui.add(egui::Slider::new(&mut settings.low_percent, 1..=98).text("Low threshold (%)")).changed();
        changed |= ui.checkbox(&mut settings.full_enabled, "Notify when fully charged").changed();
        changed |= ui.add(egui::Slider::new(&mut settings.interval_seconds, 10..=300).text("Check interval (seconds)")).changed();
        changed |= ui.checkbox(&mut settings.popup_enabled, "Show in-app alert popup").changed();
        changed |= ui.checkbox(&mut settings.sound_enabled, "Enable sound preference (native sound playback is not wired in this build)").changed();
        if changed { settings.sanitize(); self.mark_dirty(); }
        ui.label(egui::RichText::new("The Windows power API reports charge percentage and whether AC power is connected. Unsupported devices show N/A.").small().color(egui::Color32::GRAY));
    }

    fn draw_breaks(&mut self, ui: &mut egui::Ui) {
        ui.label("Work / rest cycle with acknowledgement before the break starts and before the next work cycle.");
        ui.add_space(10.0);
        let settings = &mut self.state.settings.breaks;
        let mut changed = false;
        changed |= ui.add(egui::Slider::new(&mut settings.work_minutes, 5..=180).text("Work interval (minutes)")).changed();
        changed |= ui.add(egui::Slider::new(&mut settings.break_minutes, 1..=60).text("Break interval (minutes)")).changed();
        changed |= ui.checkbox(&mut settings.require_acknowledgement, "Require acknowledgement before continuing").changed();
        changed |= ui.checkbox(&mut settings.reminder_enabled, "Enable break timer").changed();
        if changed { self.mark_dirty(); }
        ui.separator();
        ui.heading(match self.break_cycle.phase { BreakPhase::Idle => "Ready", BreakPhase::Working => "Working", BreakPhase::Resting => "On break" });
        ui.label(format!("Remaining: {}", self.break_remaining_text()));
        ui.horizontal(|ui| {
            if self.break_cycle.phase == BreakPhase::Idle && ui.button("Start work session").clicked() {
                self.break_cycle.phase = BreakPhase::Working;
                self.break_cycle.deadline = Some(Instant::now() + Duration::from_secs(u64::from(self.state.settings.breaks.work_minutes) * 60));
                self.add_history("Break reminder", "Work started", "Work timer started.");
            }
            if self.break_cycle.phase != BreakPhase::Idle && ui.button("Stop cycle").clicked() {
                self.break_cycle = BreakCycle::default();
                self.add_history("Break reminder", "Stopped", "Break cycle stopped manually.");
            }
        });
        ui.label(egui::RichText::new("This is a reminder, not an OS-level lock screen. The user can still switch applications or close the process.").small().color(egui::Color32::GRAY));
    }

    fn break_remaining_text(&self) -> String {
        self.break_cycle.deadline.map(|deadline| {
            let seconds = deadline.saturating_duration_since(Instant::now()).as_secs();
            format!("{:02}:{:02}", seconds / 60, seconds % 60)
        }).unwrap_or_else(|| "--:--".into())
    }

    fn draw_scheduled(&mut self, ui: &mut egui::Ui) {
        ui.label("Create reminders with once, daily, weekly, or monthly recurrence. A due reminder remains pending until acknowledged.");
        {
            let settings = &mut self.state.settings.scheduled;
            let mut changed = ui.add(egui::Slider::new(&mut settings.check_interval_seconds, 5..=300).text("Reminder check interval (seconds)")).changed();
            changed |= ui.checkbox(&mut settings.keep_popup_on_top, "Popup-on-top preference (OS-level topmost is not wired)").changed();
            changed |= ui.checkbox(&mut settings.play_sound, "Sound preference (native sound playback is not wired in this build)").changed();
            if changed { self.mark_dirty(); }
        }
        ui.separator();
        ui.label(egui::RichText::new("New reminder").strong());
        ui.horizontal(|ui| { ui.label("Title"); ui.text_edit_singleline(&mut self.draft_reminder_title); });
        ui.horizontal(|ui| { ui.label("Message"); ui.text_edit_singleline(&mut self.draft_reminder_message); });
        ui.horizontal(|ui| {
            ui.label("Date"); ui.add(egui::TextEdit::singleline(&mut self.draft_reminder_date).desired_width(110.0));
            ui.label("Time"); ui.add(egui::TextEdit::singleline(&mut self.draft_reminder_time).desired_width(70.0));
            egui::ComboBox::from_id_salt("reminder_recurrence").selected_text(self.draft_recurrence.label()).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.draft_recurrence, Recurrence::Once, "Once");
                ui.selectable_value(&mut self.draft_recurrence, Recurrence::Daily, "Daily");
                ui.selectable_value(&mut self.draft_recurrence, Recurrence::Weekly, "Weekly");
                ui.selectable_value(&mut self.draft_recurrence, Recurrence::Monthly, "Monthly");
            });
        });
        if ui.button("Create reminder").clicked() {
            let date = NaiveDate::parse_from_str(&self.draft_reminder_date, "%Y-%m-%d");
            let time = NaiveTime::parse_from_str(&self.draft_reminder_time, "%H:%M");
            match (date, time) {
                (Ok(date), Ok(time)) if !self.draft_reminder_title.trim().is_empty() => {
                    let reminder = ScheduledReminder::new(self.draft_reminder_title.trim().to_owned(), self.draft_reminder_message.trim().to_owned(), self.draft_recurrence, date, time);
                    self.add_history("Scheduled reminder", "Created", reminder.title.clone());
                    self.state.reminders.push(reminder);
                    self.draft_reminder_title.clear(); self.draft_reminder_message.clear();
                    self.mark_dirty();
                }
                _ => self.status_message = Some("Enter a title, a valid YYYY-MM-DD date, and a valid HH:MM time.".to_owned()),
            }
        }
        ui.separator();
        let mut remove_ids = Vec::new();
        let mut acknowledge_ids = Vec::new();
        let mut settings_changed = false;
        for reminder in &mut self.state.reminders {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    settings_changed |= ui.checkbox(&mut reminder.enabled, "").changed();
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(&reminder.title).strong());
                        ui.label(scheduler::schedule_summary(reminder));
                        if let Some(next) = scheduler::evaluate(reminder, Local::now()).next {
                            ui.label(egui::RichText::new(format!("Next: {}", next.format("%Y-%m-%d %H:%M"))).small().color(egui::Color32::GRAY));
                        }
                        if !reminder.message.trim().is_empty() { ui.label(egui::RichText::new(&reminder.message).small()); }
                        if reminder.pending_occurrence.is_some() { ui.colored_label(egui::Color32::from_rgb(205, 132, 67), "Due · waiting for acknowledgement"); }
                    });
                    if reminder.pending_occurrence.is_some() { if ui.button("Acknowledge").clicked() { acknowledge_ids.push(reminder.id); } }
                    if ui.button(if reminder.enabled { "Pause" } else { "Enable" }).clicked() { reminder.enabled = !reminder.enabled; settings_changed = true; }
                    if ui.button("Delete").clicked() { remove_ids.push(reminder.id); }
                });
            });
        }
        for id in &acknowledge_ids {
            if let Some(item) = self.state.reminders.iter_mut().find(|item| item.id == *id) {
                if let Some(occurrence) = item.pending_occurrence { scheduler::acknowledge(item, occurrence); }
            }
        }
        if !remove_ids.is_empty() { self.state.reminders.retain(|item| !remove_ids.contains(&item.id)); }
        if settings_changed || !acknowledge_ids.is_empty() || !remove_ids.is_empty() { self.mark_dirty(); }
        if self.state.reminders.is_empty() { ui.label("No reminders yet."); }
        if let Some(message) = &self.status_message { ui.colored_label(egui::Color32::from_rgb(205, 132, 67), message); }
    }

    fn draw_app_limits(&mut self, ui: &mut egui::Ui) {
        ui.label("Track the currently focused Windows application and warn when a configured daily usage budget is reached. This version warns; it does not terminate or block applications.");
        ui.horizontal(|ui| { ui.label("Executable"); ui.text_edit_singleline(&mut self.draft_usage_executable); });
        ui.add(egui::Slider::new(&mut self.draft_usage_limit_minutes, 1..=1440).text("Daily limit (minutes)"));
        if ui.button("Add usage rule").clicked() {
            let name = self.draft_usage_executable.trim().to_owned();
            if !name.is_empty() {
                self.state.usage_rules.push(AppUsageRule { id: Uuid::new_v4(), executable: name.clone(), daily_limit_minutes: self.draft_usage_limit_minutes, enabled: true, warned_today: false });
                self.add_history("App usage", "Rule created", format!("{name} · {} minutes/day", self.draft_usage_limit_minutes));
                self.draft_usage_executable.clear();
            }
        }
        ui.separator();
        ui.label(format!("Current foreground application: {}", self.foreground_executable.as_deref().unwrap_or("Unavailable")));
        let mut remove = Vec::new();
        let mut changed = false;
        let sessions = self.state.usage_sessions.clone();
        for rule in &mut self.state.usage_rules {
            ui.horizontal(|ui| {
                changed |= ui.checkbox(&mut rule.enabled, "").changed();
                ui.label(&rule.executable);
                let used = usage::usage_for_today(&sessions, &rule.executable) / 60;
                ui.label(format!("{used} / {} min", rule.daily_limit_minutes));
                if ui.button("Remove").clicked() { remove.push(rule.id); }
            });
        }
        if !remove.is_empty() { self.state.usage_rules.retain(|rule| !remove.contains(&rule.id)); changed = true; }
        if changed { self.mark_dirty(); }
    }

    fn draw_resources(&mut self, ui: &mut egui::Ui) {
        ui.label("Windows performance sampling. CPU and RAM use native Windows system APIs; disk usage uses the selected drive. Hardware temperature is not included in this migration.");
        let snapshot = self.resource_snapshot.clone();
        if let Some(snapshot) = snapshot {
            egui::Grid::new("resource_metrics").num_columns(2).show(ui, |ui| {
                ui.label("CPU"); ui.label(format_percent(snapshot.cpu_percent)); ui.end_row();
                ui.label("RAM"); ui.label(format_percent(snapshot.memory_percent)); ui.end_row();
                ui.label("Disk used"); ui.label(format_percent(snapshot.disk_used_percent)); ui.end_row();
                ui.label("Disk free"); ui.label(snapshot.disk_free_gb.map(|value| format!("{value:.1} GB")).unwrap_or_else(|| "N/A".into())); ui.end_row();
                ui.label("Drive"); ui.label(snapshot.drive); ui.end_row();
                ui.label("Last sample"); ui.label(snapshot.sampled_at.format("%Y-%m-%d %H:%M:%S").to_string()); ui.end_row();
            });
        } else { ui.label("Waiting for first sample."); }
        if ui.button("Sample now").clicked() { self.last_resource_check = Instant::now() - Duration::from_secs(3600); }
        ui.separator();
        let settings = &mut self.state.settings.resources;
        let mut changed = ui.checkbox(&mut settings.enabled, "Enable resource monitoring").changed();
        changed |= ui.add(egui::Slider::new(&mut settings.sample_interval_seconds, 5..=120).text("Interval (seconds)")).changed();
        ui.horizontal(|ui| { changed |= ui.checkbox(&mut settings.monitor_cpu, "CPU").changed(); changed |= ui.add(egui::Slider::new(&mut settings.cpu_threshold, 50.0..=100.0).text("CPU %")).changed(); });
        ui.horizontal(|ui| { changed |= ui.checkbox(&mut settings.monitor_ram, "RAM").changed(); changed |= ui.add(egui::Slider::new(&mut settings.ram_threshold, 50.0..=100.0).text("RAM %")).changed(); });
        ui.horizontal(|ui| { changed |= ui.checkbox(&mut settings.monitor_disk, "Disk").changed(); changed |= ui.add(egui::Slider::new(&mut settings.disk_threshold, 50.0..=100.0).text("Disk %")).changed(); });
        ui.horizontal(|ui| { ui.label("Drive root"); changed |= ui.text_edit_singleline(&mut settings.drive_root).changed(); });
        if changed { self.mark_dirty(); }
    }

    fn draw_internet(&mut self, ui: &mut egui::Ui) {
        ui.label("Probe an HTTP endpoint in the background. The UI remains responsive while a check is running.");
        let state = match self.connectivity_reachable { Some(true) => "Online", Some(false) => "Offline", None => "Checking / not tested" };
        ui.heading(state);
        ui.label(format!("Latency: {}", self.connectivity_latency_ms.map(|value| format!("{value} ms")).unwrap_or_else(|| "N/A".into())));
        ui.label(&self.connectivity_detail);
        if ui.button("Check now").clicked() { self.start_connectivity_now(); }
        ui.separator();
        let settings = &mut self.state.settings.connectivity;
        let mut changed = ui.checkbox(&mut settings.enabled, "Enable periodic checks").changed();
        ui.horizontal(|ui| { ui.label("Probe URL"); changed |= ui.text_edit_singleline(&mut settings.probe_url).changed(); });
        changed |= ui.add(egui::Slider::new(&mut settings.interval_seconds, 5..=300).text("Interval (seconds)")).changed();
        changed |= ui.add(egui::Slider::new(&mut settings.timeout_seconds, 2..=60).text("Timeout (seconds)")).changed();
        changed |= ui.add(egui::Slider::new(&mut settings.slow_threshold_ms, 50..=5000).text("Slow threshold (ms)")).changed();
        changed |= ui.checkbox(&mut settings.notify_disconnect, "Alert on disconnect").changed();
        changed |= ui.checkbox(&mut settings.notify_restore, "Alert on restore").changed();
        changed |= ui.checkbox(&mut settings.notify_slow, "Alert on slow response").changed();
        if changed { self.mark_dirty(); }
    }

    fn draw_checklist(&mut self, ui: &mut egui::Ui) {
        ui.label("A daily checklist for the tasks you want to complete after signing in. It resets automatically on a new local date.");
        ui.horizontal(|ui| { ui.text_edit_singleline(&mut self.draft_checklist_item); if ui.button("Add item").clicked() && !self.draft_checklist_item.trim().is_empty() {
            self.state.checklist.push(ChecklistItem { id: Uuid::new_v4(), title: self.draft_checklist_item.trim().to_owned(), completed: false });
            self.draft_checklist_item.clear(); self.mark_dirty();
        }});
        let mut remove = Vec::new();
        let mut changed = false;
        for item in &mut self.state.checklist {
            ui.horizontal(|ui| {
                changed |= ui.checkbox(&mut item.completed, &item.title).changed();
                if ui.button("Remove").clicked() { remove.push(item.id); }
            });
        }
        if !remove.is_empty() { self.state.checklist.retain(|item| !remove.contains(&item.id)); changed = true; }
        if changed { self.mark_dirty(); }
        ui.horizontal(|ui| {
            if ui.button("Reset today").clicked() { for item in &mut self.state.checklist { item.completed = false; } self.mark_dirty(); }
            if ui.button("Restore defaults").clicked() { self.state.checklist = default_checklist(); self.mark_dirty(); }
        });
    }

    fn draw_notes(&mut self, ui: &mut egui::Ui) {
        ui.label("Create and edit local notes with optional reminder timestamps. Reminders use local time in YYYY-MM-DD HH:MM format.");
        ui.horizontal(|ui| { ui.label("Title"); ui.text_edit_singleline(&mut self.draft_note_title); });
        ui.label("Note");
        ui.add(egui::TextEdit::multiline(&mut self.draft_note_body).desired_rows(3).desired_width(f32::INFINITY));
        ui.horizontal(|ui| { ui.label("Remind at"); ui.add(egui::TextEdit::singleline(&mut self.draft_note_reminder).desired_width(150.0)); ui.label("(optional)"); });
        if ui.button("Add note").clicked() && (!self.draft_note_title.trim().is_empty() || !self.draft_note_body.trim().is_empty()) {
            let reminder_text = self.draft_note_reminder.trim();
            let remind_at = if reminder_text.is_empty() { None }
                else { reminder_text.get(..10).and_then(|date_text| NaiveDate::parse_from_str(date_text, "%Y-%m-%d").ok())
                    .and_then(|date| reminder_text.get(11..).and_then(|time_text| NaiveTime::parse_from_str(time_text, "%H:%M").ok()).map(|time| date.and_time(time)))
                    .and_then(|naive| chrono::Local.from_local_datetime(&naive).earliest()) };
            if !self.draft_note_reminder.trim().is_empty() && remind_at.is_none() {
                self.status_message = Some("Note reminder must use YYYY-MM-DD HH:MM.".to_owned());
            } else {
                self.state.notes.push(StickyNote { id: Uuid::new_v4(), title: self.draft_note_title.trim().to_owned(), body: self.draft_note_body.clone(), color: "yellow".into(), pinned: true, remind_at, reminder_pending: false });
                self.draft_note_title.clear(); self.draft_note_body.clear(); self.draft_note_reminder.clear(); self.mark_dirty();
            }
        }
        ui.separator();
        let mut remove = Vec::new();
        let mut changed = false;
        for note in &mut self.state.notes {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut note.pinned, "Pin").changed();
                    changed |= ui.add(egui::TextEdit::singleline(&mut note.title).desired_width(220.0)).changed();
                    if ui.button("Delete").clicked() { remove.push(note.id); }
                });
                changed |= ui.add(egui::TextEdit::multiline(&mut note.body).desired_rows(3).desired_width(f32::INFINITY)).changed();
                ui.label(format!("Color: {}", note.color));
                if let Some(due) = note.remind_at { ui.label(format!("Reminder: {}", due.format("%Y-%m-%d %H:%M"))); }
                if note.reminder_pending { ui.colored_label(egui::Color32::from_rgb(205, 132, 67), "Reminder due · waiting for acknowledgement"); }
            });
        }
        if !remove.is_empty() { self.state.notes.retain(|note| !remove.contains(&note.id)); changed = true; }
        if changed { self.mark_dirty(); }
    }

    fn draw_file_watches(&mut self, ui: &mut egui::Ui) {
        ui.label("Poll configured files and folders for changes and stale updates. This avoids keeping a separate native watcher process alive.");
        ui.horizontal(|ui| { ui.label("Path"); ui.text_edit_singleline(&mut self.draft_watch_path); });
        ui.add(egui::Slider::new(&mut self.draft_watch_stale_hours, 1..=720).text("Stale after (hours)"));
        ui.checkbox(&mut self.draft_watch_recursive, "Include subdirectories");
        ui.checkbox(&mut self.draft_watch_notify, "Notify on content changes (stale checks remain active)");
        if ui.button("Watch path").clicked() {
            let path = self.draft_watch_path.trim().to_owned();
            if !path.is_empty() && platform::path_exists(&path) {
                self.state.watched_paths.push(WatchedPath {
                    id: Uuid::new_v4(), path: path.clone(), stale_after_hours: self.draft_watch_stale_hours,
                    include_subdirectories: self.draft_watch_recursive, notify_on_change: self.draft_watch_notify,
                    last_modified: None, last_fingerprint: None, last_stale_alert: None, last_error: None,
                });
                self.draft_watch_path.clear(); self.last_file_scan = Instant::now() - Duration::from_secs(3600); self.mark_dirty();
            } else { self.status_message = Some("Choose an existing file or folder path.".to_owned()); }
        }
        ui.separator();
        let mut remove = Vec::new();
        for watch in &mut self.state.watched_paths {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.label(&watch.path);
                    if ui.button("Remove").clicked() { remove.push(watch.id); }
                });
                ui.label(format!("Stale after {} hours · recursive: {} · notify on change: {}", watch.stale_after_hours, watch.include_subdirectories, watch.notify_on_change));
                ui.label(format!("Last modified: {}", watch.last_modified.map(|value| value.format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_else(|| "Not scanned yet".into())));
            });
        }
        if !remove.is_empty() { self.state.watched_paths.retain(|watch| !remove.contains(&watch.id)); self.mark_dirty(); }
        if let Some(message) = &self.status_message { ui.colored_label(egui::Color32::from_rgb(205, 132, 67), message); }
    }

    fn draw_silent_mode(&mut self, ui: &mut egui::Ui) {
        ui.label("Mute the default Windows playback device during a daily quiet window and optionally restore its previous mute state afterward.");
        let settings = &mut self.state.settings.silent_mode;
        let mut changed = ui.checkbox(&mut settings.enabled, "Enable silent mode schedule").changed();
        ui.horizontal(|ui| { ui.label("Start (HH:MM)"); changed |= ui.add(egui::TextEdit::singleline(&mut settings.start_time).desired_width(80.0)).changed(); });
        ui.horizontal(|ui| { ui.label("End (HH:MM)"); changed |= ui.add(egui::TextEdit::singleline(&mut settings.end_time).desired_width(80.0)).changed(); });
        changed |= ui.checkbox(&mut settings.restore_previous_mute_state, "Restore previous mute state when quiet hours end").changed();
        if changed { self.mark_dirty(); }
        ui.label(format!("Current automation: {}", if self.muted_by_app { "muted by this app" } else { "not currently muting" }));
        if ui.button("Mute now (test)").clicked() {
            match platform::set_system_mute(true) { Ok(()) => self.status_message = Some("Default output device muted.".to_owned()), Err(error) => self.status_message = Some(error) }
        }
        if ui.button("Unmute now (test)").clicked() {
            match platform::set_system_mute(false) { Ok(()) => self.status_message = Some("Default output device unmuted.".to_owned()), Err(error) => self.status_message = Some(error) }
        }
        if let Some(message) = &self.status_message { ui.colored_label(egui::Color32::from_rgb(205, 132, 67), message); }
        ui.label(egui::RichText::new("System audio control is Windows-only. If the default audio device is unavailable, the app reports the COM error instead of pretending the action succeeded.").small().color(egui::Color32::GRAY));
    }

    fn draw_activity(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(format!("{} events", self.state.history.len()));
            if ui.button("Clear history").clicked() { self.state.history.clear(); self.mark_dirty(); }
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            for entry in &self.state.history {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(entry.category.as_str()).strong());
                        ui.label(entry.event.as_str());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(entry.timestamp.format("%Y-%m-%d %H:%M:%S").to_string());
                        });
                    });
                    ui.label(&entry.details);
                });
            }
        });
    }

    fn draw_settings(&mut self, ui: &mut egui::Ui) {
        ui.label("Application settings and platform integration.");
        if ui.checkbox(&mut self.state.settings.startup_enabled, "Run at Windows sign-in").changed() { self.mark_dirty(); }
        if ui.button("Apply startup setting").clicked() {
            match platform::set_startup_on_login(self.state.settings.startup_enabled) {
                Ok(()) => self.status_message = Some("Windows startup registration updated.".to_owned()),
                Err(error) => self.status_message = Some(error),
            }
        }
        ui.separator();
        ui.label(format!("Settings file: {}", self.state_path.display()));
        ui.label("Data is stored locally as JSON. No account or cloud sync is required.");
        if let Some(message) = &self.status_message { ui.colored_label(egui::Color32::from_rgb(205, 132, 67), message); }
    }

    fn draw_alert(&mut self, context: &egui::Context) {
        let Some(alert) = self.active_alert.clone() else { return; };
        egui::Window::new(alert.title.clone())
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(context, |ui| {
                ui.label(egui::RichText::new(alert.category).small().color(egui::Color32::GRAY));
                ui.add_space(6.0);
                ui.label(alert.message);
                ui.add_space(12.0);
                if ui.button("Acknowledge").clicked() { self.acknowledge_active_alert(); }
            });
    }
}

impl Drop for DesktopUtilitiesApp {
    fn drop(&mut self) {
        if self.muted_by_app && self.state.settings.silent_mode.restore_previous_mute_state {
            if let Some(previous) = self.previous_mute_state { let _ = platform::set_system_mute(previous); }
        }
        let _ = storage::save_state(&self.state, &self.state_path);
    }
}

impl eframe::App for DesktopUtilitiesApp {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(context);
        self.draw_sidebar(context);
        egui::CentralPanel::default().show(context, |ui| {
            ui.add_space(18.0);
            ui.horizontal(|ui| { ui.add_space(18.0); ui.vertical(|ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.draw_page(ui));
            }); });
        });
        self.draw_alert(context);
        self.persist_if_dirty();
    }
}

fn same_alert(existing: &UiAlert, incoming: &UiAlert) -> bool {
    match (&existing.action, &incoming.action) {
        (AlertAction::Scheduled(existing_id, _), AlertAction::Scheduled(incoming_id, _)) => existing_id == incoming_id,
        (AlertAction::Note(existing_id), AlertAction::Note(incoming_id)) => existing_id == incoming_id,
        (AlertAction::BreakStarted, AlertAction::BreakStarted)
        | (AlertAction::BreakFinished, AlertAction::BreakFinished) => true,
        _ => {
            existing.category == incoming.category
                && existing.title == incoming.title
                && existing.message == incoming.message
        }
    }
}

fn power_text(on_external_power: Option<bool>) -> &'static str {
    match on_external_power { Some(true) => "Plugged in", Some(false) => "Running on battery", None => "Power status unavailable" }
}

fn format_percent(value: Option<f32>) -> String {
    value.map(|number| format!("{number:.0}%")).unwrap_or_else(|| "N/A".to_owned())
}
