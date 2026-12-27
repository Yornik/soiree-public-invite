//! Domain types, wire payloads shared with `soiree`'s private `:8081` API, and
//! guest input validation rules.

use jiff::{Timestamp, civil::Date, tz::Offset};
use serde::{Deserialize, Serialize};

use crate::error::AppError;

/// Canonical dietary requirement tags accepted on guest records.
pub const ALLOWED_DIETARY_TAGS: &[&str] = &[
    "vegetarian",
    "vegan",
    "halal",
    "gluten-free",
    "dairy-free",
    "nut-allergy",
    "alcohol-free",
];

/// Canonical UI and email languages (matching `soiree`).
pub const ALLOWED_LANGUAGES: &[&str] = &["en", "nl", "id"];

/// Canonical attendance statuses for each guest.
pub const ALLOWED_STATUSES: &[&str] = &["pending", "attending", "declined"];

/// Event-wide public content managed in `soiree`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EventSettings {
    pub title: String,
    #[serde(default)]
    pub edition_label: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub story: String,
    #[serde(default)]
    pub event_date: String,
    #[serde(default)]
    pub event_end_date: String,
    #[serde(default)]
    pub date_display: String,
    #[serde(default)]
    pub rsvp_deadline: String,
    #[serde(default)]
    pub venue_name: String,
    #[serde(default)]
    pub venue_address: String,
    #[serde(default)]
    pub venue_city: String,
    #[serde(default)]
    pub venue_notes: String,
    #[serde(default)]
    pub dress_code: String,
    #[serde(default)]
    pub gift_note: String,
    #[serde(default)]
    pub contact_email: String,
    #[serde(default = "default_lang")]
    pub default_language: String,
    #[serde(default = "Timestamp::now")]
    pub updated_at: Timestamp,
}

fn default_lang() -> String {
    "en".to_owned()
}

impl Default for EventSettings {
    fn default() -> Self {
        Self {
            title: "The Celebration".to_owned(),
            edition_label: "INVITATION · EDITION I".to_owned(),
            subtitle: "Ceremony followed by a long table lunch.".to_owned(),
            story: "We are gathering the people closest to us for an afternoon ceremony, good food around a long table, and unhurried conversation.\n\nNo formal evening reception, no cake cutting — just good company, honest food, and plenty of time together.".to_owned(),
            event_date: String::new(),
            event_end_date: String::new(),
            date_display: "Date to be announced".to_owned(),
            rsvp_deadline: String::new(),
            venue_name: "Venue to be announced".to_owned(),
            venue_address: String::new(),
            venue_city: String::new(),
            venue_notes: "Exact transit and arrival details will appear here once the venue is confirmed.".to_owned(),
            dress_code: "Come comfortable and festive.".to_owned(),
            gift_note: "Your presence is the gift.".to_owned(),
            contact_email: String::new(),
            default_language: "en".to_owned(),
            updated_at: Timestamp::now(),
        }
    }
}

/// One row on the day's schedule.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScheduleItem {
    pub id: String,
    #[serde(default)]
    pub position: i32,
    #[serde(default)]
    pub time_label: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub location: String,
}

/// One question-and-answer block shown on the invitation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FaqItem {
    pub id: String,
    #[serde(default)]
    pub position: i32,
    pub question: String,
    pub answer: String,
}

/// Full public event payload returned by `soiree`'s internal API.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EventDocument {
    pub settings: EventSettings,
    #[serde(default)]
    pub schedule: Vec<ScheduleItem>,
    #[serde(default)]
    pub faq: Vec<FaqItem>,
}

/// Capabilities exposed to the public UI so it renders the right controls.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct PublicCapabilities {
    pub require_invite_code: bool,
    pub email_enabled: bool,
    pub rsvp_open: bool,
    pub has_date: bool,
    pub details_redacted: bool,
}

/// Public response from `GET /api/v1/event`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublicEventResponse {
    pub event: EventDocument,
    pub capabilities: PublicCapabilities,
}

/// One invited person belonging to a household.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Guest {
    pub id: String,
    #[serde(default)]
    pub position: i32,
    pub name: String,
    pub status: String,
    #[serde(default)]
    pub dietary_tags: Vec<String>,
    #[serde(default)]
    pub dietary_notes: String,
}

/// An invited household or party returned by `soiree`'s internal API.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Household {
    pub id: String,
    pub label: String,
    pub invite_code: String,
    #[serde(default)]
    pub invite_token: String,
    #[serde(default)]
    pub greeting: String,
    #[serde(default)]
    pub email: String,
    #[serde(default = "default_lang")]
    pub language: String,
    pub max_guests: i32,
    #[serde(default)]
    pub invited_segments: Vec<String>,
    #[serde(default)]
    pub song_request: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub responded_at: Option<Timestamp>,
    #[serde(default)]
    pub guests: Vec<Guest>,
}

/// Guest input submitted during initial RSVP or OTP-authenticated update.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuestReplyInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    pub status: String,
    #[serde(default)]
    pub dietary_tags: Vec<String>,
    #[serde(default)]
    pub dietary_notes: String,
}

/// Aggregate attendance counts returned by `soiree` for `/metrics`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SummaryCounts {
    pub households_total: i64,
    pub households_responded: i64,
    pub guests_attending: i64,
    pub guests_declined: i64,
    pub guests_pending: i64,
}

/// Result of requesting a fresh 6-digit OTP from `soiree`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OtpIssueResult {
    pub issued: bool,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub language: String,
}

/// Result of verifying a 6-digit OTP against `soiree`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OtpVerifyResult {
    pub session_token: String,
    pub ttl_seconds: i64,
    pub household: Household,
}

/// Normalize an invite code to trimmed ASCII uppercase.
pub fn normalize_invite_code(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

/// Normalize an email address for lookup and storage.
pub fn normalize_email(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

/// Basic RFC-pragmatic email validation without pulling a regex engine.
pub fn validate_email(raw: &str) -> Result<String, AppError> {
    let email = normalize_email(raw);
    if email.is_empty() || email.len() > 254 {
        return Err(AppError::bad_request(
            "invalid_email",
            "Enter a valid email address.",
        ));
    }
    if email.chars().any(char::is_whitespace) || email.chars().any(char::is_control) {
        return Err(AppError::bad_request(
            "invalid_email",
            "Email address cannot contain spaces or control characters.",
        ));
    }
    let mut parts = email.split('@');
    let local = parts.next().unwrap_or_default();
    let domain = parts.next().unwrap_or_default();
    if parts.next().is_some()
        || local.is_empty()
        || local.len() > 64
        || domain.len() < 3
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || domain.contains("..")
    {
        return Err(AppError::bad_request(
            "invalid_email",
            "Enter a valid email address.",
        ));
    }
    Ok(email)
}

/// Mask an email for public display (for example `y***@example.com`).
pub fn mask_email(email: &str) -> String {
    let mut parts = email.splitn(2, '@');
    let local = parts.next().unwrap_or_default();
    let domain = parts.next().unwrap_or_default();
    if local.is_empty() || domain.is_empty() {
        return String::new();
    }
    let first = local.chars().next().unwrap_or('*');
    format!("{first}***@{domain}")
}

/// Validate language code (`en`, `nl`, `id`).
pub fn validate_language(raw: &str) -> Result<String, AppError> {
    let lang = raw.trim().to_ascii_lowercase();
    if ALLOWED_LANGUAGES.contains(&lang.as_str()) {
        Ok(lang)
    } else {
        Err(AppError::bad_request(
            "invalid_language",
            "Language must be one of: en, nl, id.",
        ))
    }
}

/// Validate a guest's attendance status.
pub fn validate_status(raw: &str, allow_pending: bool) -> Result<String, AppError> {
    let status = raw.trim().to_ascii_lowercase();
    let valid = if allow_pending {
        ALLOWED_STATUSES.contains(&status.as_str())
    } else {
        status == "attending" || status == "declined"
    };
    if valid {
        Ok(status)
    } else {
        Err(AppError::bad_request(
            "invalid_status",
            if allow_pending {
                "Status must be attending, declined, or pending."
            } else {
                "Choose attending or declined for every guest."
            },
        ))
    }
}

/// Validate and deduplicate dietary tags against the allowlist.
pub fn validate_dietary_tags(raw: &[String]) -> Result<Vec<String>, AppError> {
    let mut out = Vec::new();
    for tag in raw {
        let normalized = tag.trim().to_ascii_lowercase();
        if normalized.is_empty() {
            continue;
        }
        if !ALLOWED_DIETARY_TAGS.contains(&normalized.as_str()) {
            return Err(AppError::bad_request(
                "invalid_dietary_tag",
                format!("Unsupported dietary tag: {normalized}"),
            ));
        }
        if !out.contains(&normalized) {
            out.push(normalized);
        }
    }
    Ok(out)
}

/// Validate short text fields with an upper character count bound and control
/// character rejection.
pub fn clean_text(raw: &str, field: &str, max_chars: usize) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\r' && c != '\t')
    {
        return Err(AppError::bad_request(
            "invalid_text",
            format!("{field} contains unsupported control characters."),
        ));
    }
    if trimmed.chars().count() > max_chars {
        return Err(AppError::bad_request(
            "field_too_long",
            format!("{field} must be at most {max_chars} characters."),
        ));
    }
    Ok(trimmed.to_owned())
}

/// Validate guest replies before forwarding to `soiree`.
pub fn validate_guest_inputs(raw: &[GuestReplyInput]) -> Result<Vec<GuestReplyInput>, AppError> {
    if raw.is_empty() {
        return Err(AppError::bad_request(
            "guests_required",
            "Add at least one guest to your reply.",
        ));
    }
    if raw.len() > 12 {
        return Err(AppError::bad_request(
            "too_many_guests",
            "Too many guests in one RSVP submission.",
        ));
    }
    let mut out = Vec::with_capacity(raw.len());
    for item in raw {
        let name = clean_text(&item.name, "guest name", 120)?;
        if name.is_empty() {
            return Err(AppError::bad_request(
                "guest_name_required",
                "Every guest needs a name.",
            ));
        }
        let status = validate_status(&item.status, false)?;
        let dietary_tags = validate_dietary_tags(&item.dietary_tags)?;
        let dietary_notes = clean_text(&item.dietary_notes, "dietary_notes", 300)?;
        let id = item
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .map(str::to_owned);
        out.push(GuestReplyInput {
            id,
            name,
            status,
            dietary_tags,
            dietary_notes,
        });
    }
    Ok(out)
}

/// Return true when RSVPs are currently open relative to `rsvp_deadline` (UTC date).
pub fn is_rsvp_open(rsvp_deadline: &str, now: Timestamp) -> bool {
    let trimmed = rsvp_deadline.trim();
    if trimmed.is_empty() {
        return true;
    }
    if let Ok(date) = trimmed.parse::<Date>() {
        return Offset::UTC.to_datetime(now).date() <= date;
    }
    if let Ok(ts) = trimmed.parse::<Timestamp>() {
        return now <= ts;
    }
    true
}

/// Redact sensitive location, contact, and itinerary fields when
/// `SPI_HIDE_PUBLIC_DETAILS` is on.
pub fn redact_event(mut doc: EventDocument) -> EventDocument {
    doc.settings.venue_name.clear();
    doc.settings.venue_address.clear();
    doc.settings.venue_city.clear();
    doc.settings.venue_notes.clear();
    doc.settings.contact_email.clear();
    doc.schedule.clear();
    doc.faq.clear();
    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_validation_and_masking() {
        assert_eq!(
            validate_email("  Guest@Example.COM ").ok().as_deref(),
            Some("guest@example.com")
        );
        assert!(validate_email("not-an-email").is_err());
        assert!(validate_email("a@b").is_err());
        assert!(validate_email("a b@example.com").is_err());
        assert_eq!(mask_email("guest@example.org"), "g***@example.org");
    }

    #[test]
    fn deadline_enforcement() {
        let before: Timestamp = "2027-06-01T12:00:00Z".parse().unwrap();
        let after: Timestamp = "2027-06-03T12:00:00Z".parse().unwrap();
        assert!(is_rsvp_open("2027-06-02", before));
        assert!(!is_rsvp_open("2027-06-02", after));
        assert!(is_rsvp_open("", after));
    }
}
