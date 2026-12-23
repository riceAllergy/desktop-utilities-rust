use chrono::NaiveTime;

pub fn is_inside_quiet_window(now: NaiveTime, start: NaiveTime, end: NaiveTime) -> bool {
    if start == end { return false; }
    if start < end { now >= start && now < end } else { now >= start || now < end }
}

pub fn parse_time(value: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(value.trim(), "%H:%M").ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveTime;

    #[test]
    fn handles_overnight_quiet_period() {
        let start = NaiveTime::from_hms_opt(22, 0, 0).unwrap();
        let end = NaiveTime::from_hms_opt(7, 0, 0).unwrap();
        assert!(is_inside_quiet_window(NaiveTime::from_hms_opt(23, 30, 0).unwrap(), start, end));
        assert!(is_inside_quiet_window(NaiveTime::from_hms_opt(6, 30, 0).unwrap(), start, end));
        assert!(!is_inside_quiet_window(NaiveTime::from_hms_opt(12, 0, 0).unwrap(), start, end));
    }
}
