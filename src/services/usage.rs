use chrono::{Local, NaiveDate};

use crate::model::{AppUsageRule, UsageSession};

pub fn record_foreground_usage(
    sessions: &mut Vec<UsageSession>,
    executable: &str,
    seconds: u64,
    today: NaiveDate,
) {
    let key = executable.trim().to_ascii_lowercase();
    if key.is_empty() { return; }
    if let Some(session) = sessions.iter_mut().find(|item| item.date == today && item.executable.eq_ignore_ascii_case(&key)) {
        session.seconds = session.seconds.saturating_add(seconds);
    } else {
        sessions.push(UsageSession { date: today, executable: key, seconds });
    }
    sessions.retain(|session| session.date == today);
}

pub fn usage_for_today(sessions: &[UsageSession], executable: &str) -> u64 {
    let today = Local::now().date_naive();
    sessions.iter()
        .filter(|item| item.date == today && item.executable.eq_ignore_ascii_case(executable.trim()))
        .map(|item| item.seconds)
        .sum()
}

pub fn mark_rule_warning(rule: &mut AppUsageRule, sessions: &[UsageSession]) -> bool {
    let used = usage_for_today(sessions, &rule.executable);
    let exceeded = used >= u64::from(rule.daily_limit_minutes).saturating_mul(60);
    if !exceeded { rule.warned_today = false; }
    if exceeded && !rule.warned_today {
        rule.warned_today = true;
        return true;
    }
    false
}
