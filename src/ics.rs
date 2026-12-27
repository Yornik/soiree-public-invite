//! RFC 5545 iCalendar (`.ics`) generator for confirmed guests.
//!
//! Only emits an event when `event_date` is set; returns `None` while the
//! event is still in "date to be announced" mode.

use jiff::{SignedDuration, Timestamp, civil::Date};

use crate::models::EventSettings;

/// Build a complete `text/calendar` document for the event, or `None` when no
/// machine-parseable `event_date` has been set yet.
pub fn build_ics(settings: &EventSettings, base_url: &str) -> Option<String> {
    let raw_start = settings.event_date.trim();
    if raw_start.is_empty() {
        return None;
    }

    let (dtstart_line, dtend_line) = if let Ok(start_utc) = raw_start.parse::<Timestamp>() {
        let end_utc = settings
            .event_end_date
            .trim()
            .parse::<Timestamp>()
            .ok()
            .or_else(|| start_utc.checked_add(SignedDuration::from_hours(5)).ok())
            .unwrap_or(start_utc);
        (
            format!("DTSTART:{}", start_utc.strftime("%Y%m%dT%H%M%SZ")),
            format!("DTEND:{}", end_utc.strftime("%Y%m%dT%H%M%SZ")),
        )
    } else if let Ok(start_date) = raw_start.parse::<Date>() {
        let end_date = settings
            .event_end_date
            .trim()
            .parse::<Date>()
            .ok()
            .and_then(|d| d.tomorrow().ok())
            .or_else(|| start_date.tomorrow().ok())
            .unwrap_or(start_date);
        (
            format!("DTSTART;VALUE=DATE:{}", start_date.strftime("%Y%m%d")),
            format!("DTEND;VALUE=DATE:{}", end_date.strftime("%Y%m%d")),
        )
    } else {
        return None;
    };

    let dtstamp = Timestamp::now().strftime("%Y%m%dT%H%M%SZ");
    let host = base_url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("soiree.local");
    let uid = format!("event@{host}");

    let location_parts: Vec<&str> = [
        settings.venue_name.trim(),
        settings.venue_address.trim(),
        settings.venue_city.trim(),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect();
    let location = location_parts.join(", ");

    let mut description = String::new();
    if !settings.subtitle.trim().is_empty() {
        description.push_str(settings.subtitle.trim());
    }
    if !settings.venue_notes.trim().is_empty() {
        if !description.is_empty() {
            description.push_str("\n\n");
        }
        description.push_str(settings.venue_notes.trim());
    }
    if !base_url.is_empty() {
        if !description.is_empty() {
            description.push_str("\n\n");
        }
        description.push_str(base_url);
    }

    let mut lines = vec![
        "BEGIN:VCALENDAR".to_owned(),
        "VERSION:2.0".to_owned(),
        "PRODID:-//soiree-public-invite//EN".to_owned(),
        "CALSCALE:GREGORIAN".to_owned(),
        "METHOD:PUBLISH".to_owned(),
        "BEGIN:VEVENT".to_owned(),
        format!("UID:{}", escape_ics(&uid)),
        format!("DTSTAMP:{dtstamp}"),
        dtstart_line,
        dtend_line,
        format!("SUMMARY:{}", escape_ics(&settings.title)),
    ];
    if !location.is_empty() {
        lines.push(format!("LOCATION:{}", escape_ics(&location)));
    }
    if !description.is_empty() {
        lines.push(format!("DESCRIPTION:{}", escape_ics(&description)));
    }
    if !base_url.is_empty() {
        let safe_uri = sanitize_ics_uri(base_url);
        if !safe_uri.is_empty() {
            lines.push(format!("URL:{safe_uri}"));
        }
    }
    lines.push("END:VEVENT".to_owned());
    lines.push("END:VCALENDAR".to_owned());

    let mut out = String::new();
    for line in lines {
        out.push_str(&fold_line(&line));
        out.push_str("\r\n");
    }
    Some(out)
}

fn escape_ics(raw: &str) -> String {
    let normalized = raw
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace("\r\n", "\\n")
        .replace('\n', "\\n")
        .replace('\r', "");
    normalized.chars().filter(|c| !c.is_control()).collect()
}

/// Sanitize a URI value per RFC 5545 §3.8.4.6 without applying TEXT escaping
/// to valid URI delimiters such as `,` and `;`.
fn sanitize_ics_uri(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .collect()
}

/// Fold content lines at 75 octets with CRLF + single space per RFC 5545 §3.1.
fn fold_line(line: &str) -> String {
    let mut result = String::with_capacity(line.len());
    let mut current_bytes = 0_usize;
    for ch in line.chars() {
        let ch_len = ch.len_utf8();
        if current_bytes + ch_len > 75 {
            result.push_str("\r\n ");
            current_bytes = 1;
        }
        result.push(ch);
        current_bytes += ch_len;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tbd_returns_none() {
        let settings = EventSettings::default();
        assert!(build_ics(&settings, "https://example.test").is_none());
    }

    #[test]
    fn rfc3339_date_emits_valid_vcalendar() {
        let settings = EventSettings {
            title: "Ada & Bram".to_owned(),
            event_date: "2027-09-18T13:00:00+02:00".to_owned(),
            venue_name: "The Old Foundry".to_owned(),
            ..EventSettings::default()
        };
        let ics = build_ics(&settings, "https://rsvp.example.test");
        assert!(ics.is_some());
        if let Some(body) = ics {
            assert!(body.contains("DTSTART:20270918T110000Z\r\n"));
            assert!(body.contains("SUMMARY:Ada & Bram\r\n"));
            assert!(body.contains("LOCATION:The Old Foundry\r\n"));
            assert!(body.contains("URL:https://rsvp.example.test\r\n"));
        }
    }

    #[test]
    fn neutralizes_crlf_and_control_injection_and_preserves_uri_delimiters() {
        let settings = EventSettings {
            title: "Celebration\r\nATTENDEE:mailto:evil@example.test\x07".to_owned(),
            event_date: "2027-09-18".to_owned(),
            ..EventSettings::default()
        };
        let ics = build_ics(&settings, "https://rsvp.example.test/a;b,c");
        assert!(ics.is_some());
        if let Some(body) = ics {
            assert!(!body.contains("\r\nATTENDEE:"));
            assert!(!body.contains('\x07'));
            assert!(body.contains("URL:https://rsvp.example.test/a;b,c\r\n"));
        }
    }
}
