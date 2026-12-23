use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};

use crate::model::{Recurrence, ScheduledReminder};

#[derive(Debug, Clone)]
pub struct ReminderEvaluation {
    pub due: Option<chrono::DateTime<Local>>,
    pub next: Option<chrono::DateTime<Local>>,
}

pub fn evaluate(reminder: &ScheduledReminder, now: chrono::DateTime<Local>) -> ReminderEvaluation {
    if !reminder.enabled {
        return ReminderEvaluation { due: None, next: None };
    }

    if let Some(pending) = reminder.pending_occurrence {
        return ReminderEvaluation { due: Some(pending), next: next_after(reminder, pending) };
    }

    let previous = previous_occurrence(reminder, now);
    let due = previous.filter(|candidate| {
        reminder.acknowledged_occurrence.map(|ack| *candidate > ack).unwrap_or(true)
    });
    let next_reference = due.unwrap_or(now);
    ReminderEvaluation { due, next: next_after(reminder, next_reference) }
}

pub fn acknowledge(reminder: &mut ScheduledReminder, occurrence: chrono::DateTime<Local>) {
    reminder.acknowledged_occurrence = Some(occurrence);
    reminder.pending_occurrence = None;
}

pub fn schedule_summary(reminder: &ScheduledReminder) -> String {
    match reminder.recurrence {
        Recurrence::Once => format!("Once · {} at {}", reminder.start_date, reminder.time.format("%H:%M")),
        Recurrence::Daily => format!("Every day at {}", reminder.time.format("%H:%M")),
        Recurrence::Weekly => {
            let day = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].get(reminder.weekly_day.min(6) as usize).copied().unwrap_or("Mon");
            format!("Every {} at {}", day, reminder.time.format("%H:%M"))
        }
        Recurrence::Monthly => format!("Day {} monthly at {}", reminder.monthly_day, reminder.time.format("%H:%M")),
    }
}

fn previous_occurrence(reminder: &ScheduledReminder, now: chrono::DateTime<Local>) -> Option<chrono::DateTime<Local>> {
    let first = first_occurrence(reminder)?;
    if now < first { return None; }

    let candidate = match reminder.recurrence {
        Recurrence::Once => first,
        Recurrence::Daily => {
            let candidate = local_datetime(now.date_naive(), reminder.time)?;
            if candidate > now { local_datetime(now.date_naive() - Duration::days(1), reminder.time)? } else { candidate }
        }
        Recurrence::Weekly => {
            let weekday = reminder.weekly_day.min(6) as i64;
            let current_weekday = now.weekday().num_days_from_monday() as i64;
            let days_back = (current_weekday - weekday).rem_euclid(7);
            let mut candidate_date = now.date_naive() - Duration::days(days_back);
            let mut candidate = local_datetime(candidate_date, reminder.time)?;
            if candidate > now {
                candidate_date -= Duration::days(7);
                candidate = local_datetime(candidate_date, reminder.time)?;
            }
            candidate
        }
        Recurrence::Monthly => {
            let mut candidate = monthly_occurrence(now.year(), now.month(), reminder.monthly_day, reminder.time)?;
            if candidate > now {
                let (year, month) = previous_month(now.year(), now.month());
                candidate = monthly_occurrence(year, month, reminder.monthly_day, reminder.time)?;
            }
            candidate
        }
    };

    if candidate < first { None } else { Some(candidate) }
}

fn first_occurrence(reminder: &ScheduledReminder) -> Option<chrono::DateTime<Local>> {
    match reminder.recurrence {
        Recurrence::Once | Recurrence::Daily => local_datetime(reminder.start_date, reminder.time),
        Recurrence::Weekly => {
            let target = reminder.weekly_day.min(6);
            let offset = (target + 7 - reminder.start_date.weekday().num_days_from_monday()) % 7;
            local_datetime(reminder.start_date + Duration::days(offset as i64), reminder.time)
        }
        Recurrence::Monthly => {
            let mut candidate = monthly_occurrence(
                reminder.start_date.year(), reminder.start_date.month(), reminder.monthly_day, reminder.time,
            )?;
            let start = local_datetime(reminder.start_date, reminder.time)?;
            if candidate < start {
                let (year, month) = next_month(reminder.start_date.year(), reminder.start_date.month());
                candidate = monthly_occurrence(year, month, reminder.monthly_day, reminder.time)?;
            }
            Some(candidate)
        }
    }
}

fn next_after(reminder: &ScheduledReminder, reference: chrono::DateTime<Local>) -> Option<chrono::DateTime<Local>> {
    let first = first_occurrence(reminder)?;
    if reference < first { return Some(first); }
    match reminder.recurrence {
        Recurrence::Once => None,
        Recurrence::Daily => {
            let date = reference.date_naive() + Duration::days(1);
            local_datetime(date, reminder.time)
        }
        Recurrence::Weekly => {
            let target = reminder.weekly_day.min(6) as i64;
            let current = reference.weekday().num_days_from_monday() as i64;
            let mut days_forward = (target - current).rem_euclid(7);
            let candidate_today = local_datetime(reference.date_naive(), reminder.time)?;
            if days_forward == 0 && candidate_today <= reference { days_forward = 7; }
            local_datetime(reference.date_naive() + Duration::days(days_forward), reminder.time)
        }
        Recurrence::Monthly => {
            let mut candidate = monthly_occurrence(reference.year(), reference.month(), reminder.monthly_day, reminder.time)?;
            if candidate <= reference {
                let (year, month) = next_month(reference.year(), reference.month());
                candidate = monthly_occurrence(year, month, reminder.monthly_day, reminder.time)?;
            }
            Some(candidate)
        }
    }
}

fn monthly_occurrence(year: i32, month: u32, day: u32, time: NaiveTime) -> Option<chrono::DateTime<Local>> {
    let last_day = days_in_month(year, month)?;
    local_datetime(NaiveDate::from_ymd_opt(year, month, day.clamp(1, last_day))?, time)
}

fn days_in_month(year: i32, month: u32) -> Option<u32> {
    let first_next = if month == 12 { NaiveDate::from_ymd_opt(year + 1, 1, 1)? }
        else { NaiveDate::from_ymd_opt(year, month + 1, 1)? };
    Some((first_next - Duration::days(1)).day())
}

fn local_datetime(date: NaiveDate, time: NaiveTime) -> Option<chrono::DateTime<Local>> {
    let naive = NaiveDateTime::new(date, time);
    Local.from_local_datetime(&naive).earliest()
}

fn next_month(year: i32, month: u32) -> (i32, u32) {
    if month == 12 { (year + 1, 1) } else { (year, month + 1) }
}

fn previous_month(year: i32, month: u32) -> (i32, u32) {
    if month == 1 { (year - 1, 12) } else { (year, month - 1) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, NaiveDate, NaiveTime};
    use uuid::Uuid;

    fn reminder(recurrence: Recurrence) -> ScheduledReminder {
        ScheduledReminder {
            id: Uuid::new_v4(),
            title: "Test".into(), message: String::new(), enabled: true,
            recurrence, start_date: NaiveDate::from_ymd_opt(2025, 1, 1).unwrap(),
            time: NaiveTime::from_hms_opt(9, 0, 0).unwrap(), weekly_day: 2, monthly_day: 31,
            acknowledged_occurrence: None, pending_occurrence: None,
        }
    }

    #[test]
    fn daily_reminder_returns_latest_missed_occurrence() {
        let item = reminder(Recurrence::Daily);
        let now = Local.with_ymd_and_hms(2025, 1, 3, 10, 0, 0).unwrap();
        let result = evaluate(&item, now);
        assert_eq!(result.due.unwrap().date_naive(), NaiveDate::from_ymd_opt(2025, 1, 3).unwrap());
        assert_eq!(result.next.unwrap().date_naive(), NaiveDate::from_ymd_opt(2025, 1, 4).unwrap());
    }

    #[test]
    fn monthly_day_is_clamped_to_month_end() {
        let item = reminder(Recurrence::Monthly);
        let now = Local.with_ymd_and_hms(2025, 2, 28, 10, 0, 0).unwrap();
        let result = evaluate(&item, now);
        assert_eq!(result.due.unwrap().date_naive(), NaiveDate::from_ymd_opt(2025, 2, 28).unwrap());
    }

    #[test]
    fn weekly_reminder_uses_the_configured_weekday() {
        let item = reminder(Recurrence::Weekly);
        let now = Local.with_ymd_and_hms(2025, 1, 8, 10, 0, 0).unwrap();
        let result = evaluate(&item, now);
        assert_eq!(result.due.unwrap().date_naive(), NaiveDate::from_ymd_opt(2025, 1, 8).unwrap());
        assert_eq!(result.next.unwrap().date_naive(), NaiveDate::from_ymd_opt(2025, 1, 15).unwrap());
    }
}
