use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    pub settings: AppSettings,
    pub reminders: Vec<ScheduledReminder>,
    pub checklist: Vec<ChecklistItem>,
    pub notes: Vec<StickyNote>,
    pub watched_paths: Vec<WatchedPath>,
    pub usage_rules: Vec<AppUsageRule>,
    pub usage_sessions: Vec<UsageSession>,
    pub history: Vec<HistoryEntry>,
    pub checklist_date: Option<NaiveDate>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            settings: AppSettings::default(),
            reminders: Vec::new(),
            checklist: default_checklist(),
            notes: Vec::new(),
            watched_paths: Vec::new(),
            usage_rules: Vec::new(),
            usage_sessions: Vec::new(),
            history: Vec::new(),
            checklist_date: Some(Local::now().date_naive()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub battery: BatterySettings,
    pub breaks: BreakSettings,
    pub scheduled: ScheduledSettings,
    pub resources: ResourceSettings,
    pub connectivity: ConnectivitySettings,
    pub silent_mode: SilentModeSettings,
    pub startup_enabled: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            battery: BatterySettings::default(),
            breaks: BreakSettings::default(),
            scheduled: ScheduledSettings::default(),
            resources: ResourceSettings::default(),
            connectivity: ConnectivitySettings::default(),
            silent_mode: SilentModeSettings::default(),
            startup_enabled: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BatterySettings {
    pub high_enabled: bool,
    pub high_percent: u8,
    pub low_enabled: bool,
    pub low_percent: u8,
    pub full_enabled: bool,
    pub interval_seconds: u64,
    pub popup_enabled: bool,
    pub sound_enabled: bool,
}

impl Default for BatterySettings {
    fn default() -> Self {
        Self {
            high_enabled: true,
            high_percent: 80,
            low_enabled: true,
            low_percent: 20,
            full_enabled: true,
            interval_seconds: 30,
            popup_enabled: true,
            sound_enabled: true,
        }
    }
}

impl BatterySettings {
    pub fn sanitize(&mut self) {
        self.high_percent = self.high_percent.clamp(2, 99);
        self.low_percent = self.low_percent.clamp(1, 98);
        if self.low_percent >= self.high_percent {
            self.high_percent = (self.low_percent + 1).min(99);
        }
        self.interval_seconds = self.interval_seconds.clamp(10, 3600);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BreakSettings {
    pub work_minutes: u16,
    pub break_minutes: u16,
    pub require_acknowledgement: bool,
    pub reminder_enabled: bool,
}

impl Default for BreakSettings {
    fn default() -> Self {
        Self {
            work_minutes: 50,
            break_minutes: 5,
            require_acknowledgement: true,
            reminder_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScheduledSettings {
    pub check_interval_seconds: u64,
    pub keep_popup_on_top: bool,
    pub play_sound: bool,
}

impl Default for ScheduledSettings {
    fn default() -> Self {
        Self {
            check_interval_seconds: 20,
            keep_popup_on_top: true,
            play_sound: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ResourceSettings {
    pub enabled: bool,
    pub sample_interval_seconds: u64,
    pub monitor_cpu: bool,
    pub cpu_threshold: f32,
    pub monitor_ram: bool,
    pub ram_threshold: f32,
    pub monitor_disk: bool,
    pub disk_threshold: f32,
    pub drive_root: String,
}

impl Default for ResourceSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            sample_interval_seconds: 10,
            monitor_cpu: true,
            cpu_threshold: 90.0,
            monitor_ram: true,
            ram_threshold: 90.0,
            monitor_disk: true,
            disk_threshold: 90.0,
            drive_root: "C:\\".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectivitySettings {
    pub enabled: bool,
    pub probe_url: String,
    pub interval_seconds: u64,
    pub timeout_seconds: u64,
    pub slow_threshold_ms: u64,
    pub notify_disconnect: bool,
    pub notify_restore: bool,
    pub notify_slow: bool,
}

impl Default for ConnectivitySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            probe_url: "https://www.msftconnecttest.com/connecttest.txt".to_owned(),
            interval_seconds: 20,
            timeout_seconds: 8,
            slow_threshold_ms: 800,
            notify_disconnect: true,
            notify_restore: true,
            notify_slow: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SilentModeSettings {
    pub enabled: bool,
    pub start_time: String,
    pub end_time: String,
    pub restore_previous_mute_state: bool,
}

impl Default for SilentModeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            start_time: "22:00".to_owned(),
            end_time: "07:00".to_owned(),
            restore_previous_mute_state: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledReminder {
    pub id: Uuid,
    pub title: String,
    pub message: String,
    pub enabled: bool,
    pub recurrence: Recurrence,
    pub start_date: NaiveDate,
    pub time: NaiveTime,
    pub weekly_day: u32,
    pub monthly_day: u32,
    pub acknowledged_occurrence: Option<DateTime<Local>>,
    pub pending_occurrence: Option<DateTime<Local>>,
}

impl ScheduledReminder {
    pub fn new(title: String, message: String, recurrence: Recurrence, date: NaiveDate, time: NaiveTime) -> Self {
        Self {
            id: Uuid::new_v4(),
            title,
            message,
            enabled: true,
            recurrence,
            start_date: date,
            time,
            weekly_day: date.weekday().num_days_from_monday(),
            monthly_day: date.day().clamp(1, 31),
            acknowledged_occurrence: None,
            pending_occurrence: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Recurrence {
    Once,
    Daily,
    Weekly,
    Monthly,
}

impl Default for Recurrence {
    fn default() -> Self { Self::Once }
}

impl Recurrence {
    pub fn label(self) -> &'static str {
        match self {
            Self::Once => "Once",
            Self::Daily => "Daily",
            Self::Weekly => "Weekly",
            Self::Monthly => "Monthly",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChecklistItem {
    pub id: Uuid,
    pub title: String,
    pub completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StickyNote {
    pub id: Uuid,
    pub title: String,
    pub body: String,
    pub color: String,
    pub pinned: bool,
    pub remind_at: Option<DateTime<Local>>,
    #[serde(default)]
    pub reminder_pending: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchedPath {
    pub id: Uuid,
    pub path: String,
    pub stale_after_hours: u64,
    pub include_subdirectories: bool,
    pub notify_on_change: bool,
    pub last_modified: Option<DateTime<Local>>,
    pub last_fingerprint: Option<String>,
    pub last_stale_alert: Option<NaiveDate>,
    #[serde(default)]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUsageRule {
    pub id: Uuid,
    pub executable: String,
    pub daily_limit_minutes: u32,
    pub enabled: bool,
    pub warned_today: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageSession {
    pub date: NaiveDate,
    pub executable: String,
    pub seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub timestamp: DateTime<Local>,
    pub category: String,
    pub event: String,
    pub details: String,
}

pub fn default_checklist() -> Vec<ChecklistItem> {
    ["Open required work applications", "Connect VPN or work network", "Check calendar and priorities", "Connect charger if needed"]
        .into_iter()
        .map(|title| ChecklistItem { id: Uuid::new_v4(), title: title.to_owned(), completed: false })
        .collect()
}
