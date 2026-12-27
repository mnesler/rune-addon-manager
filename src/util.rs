//! Small formatting helpers.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// "just now", "5 min ago", "3 h ago", "2 d ago", "never".
pub fn ago(ms: Option<i64>) -> String {
    let Some(ms) = ms else { return "never".into() };
    let s = ((now_ms() - ms) / 1000).max(1);
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", (s + 30) / 60),
        3600..=86399 => format!("{} h ago", (s + 1800) / 3600),
        _ => format!("{} d ago", (s + 43200) / 86400),
    }
}

/// `2026-11-03T12:00:00Z` -> "Nov 3, 2026".
pub fn short_date(iso: &str) -> Option<String> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (y, m, d) = (iso.get(0..4)?, iso.get(5..7)?.parse::<usize>().ok()?, iso.get(8..10)?.parse::<u32>().ok()?);
    Some(format!("{} {d}, {y}", MONTHS.get(m.checked_sub(1)?)?))
}

pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_plurals() {
        assert_eq!(short_date("2026-11-03T12:00:00Z").as_deref(), Some("Nov 3, 2026"));
        assert_eq!(short_date("garbage"), None);
        assert_eq!(plural(1, "addon", "addons"), "1 addon");
        assert_eq!(plural(0, "addon", "addons"), "0 addons");
        assert_eq!(ago(None), "never");
        assert_eq!(ago(Some(now_ms() - 5 * 60_000)), "5 min ago");
    }
}
