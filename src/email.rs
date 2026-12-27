//! Outbound email delivery via the Resend HTTP API.
//!
//! Sends two localized (`en`, `nl`, `id`) transactional emails:
//! - 6-digit OTP verification codes for passwordless RSVP editing
//! - RSVP confirmation and update receipts

use std::{fmt::Write as _, sync::Arc, time::Duration};

use serde::Serialize;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::{
    config::Config,
    models::{EventSettings, Household},
};

/// Maximum concurrent background OTP emails dispatched to Resend.
const MAX_CONCURRENT_OTP_EMAILS: usize = 16;

/// Hard upper bound on Resend error response reads.
const MAX_RESEND_ERROR_BYTES: usize = 64 * 1024;

/// Maximum sanitized characters logged from a Resend error body.
const MAX_LOGGED_ERROR_CHARS: usize = 256;

/// Outcome of an outbound email attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailOutcome {
    Sent,
    Skipped,
    Failed,
}

/// Thin HTTP client for the Resend `/emails` endpoint.
#[derive(Clone)]
pub struct Mailer {
    client: reqwest::Client,
    api_key: Option<String>,
    api_url: String,
    from: Option<String>,
    reply_to: Option<String>,
    otp_permits: Arc<Semaphore>,
}

#[derive(Serialize)]
struct ResendRequest<'a> {
    from: &'a str,
    to: [&'a str; 1],
    #[serde(skip_serializing_if = "Option::is_none")]
    reply_to: Option<&'a str>,
    subject: &'a str,
    html: &'a str,
    text: &'a str,
}

impl Mailer {
    /// Construct a mailer from startup config.
    pub fn from_config(config: &Config) -> Result<Self, reqwest::Error> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!(
                env!("CARGO_PKG_NAME"),
                "/",
                env!("CARGO_PKG_VERSION")
            ))
            .build()?;
        Ok(Self {
            client,
            api_key: config.resend_api_key.clone(),
            api_url: config.resend_api_url.clone(),
            from: config.email_from.clone(),
            reply_to: config.email_reply_to.clone(),
            otp_permits: Arc::new(Semaphore::new(MAX_CONCURRENT_OTP_EMAILS)),
        })
    }

    pub fn is_enabled(&self) -> bool {
        self.api_key.is_some() && self.from.is_some()
    }

    /// Acquires a bounded concurrency permit for background OTP dispatch so a
    /// burst of requests cannot spawn unbounded tasks.
    pub fn try_acquire_otp_permit(&self) -> Option<OwnedSemaphorePermit> {
        Arc::clone(&self.otp_permits).try_acquire_owned().ok()
    }

    /// Send a 6-digit OTP email for editing an existing RSVP.
    pub async fn send_otp(
        &self,
        to: &str,
        code: &str,
        lang: &str,
        event: &EventSettings,
    ) -> MailOutcome {
        let (subject, html, text) = render_otp_parts(code, lang, event);
        self.dispatch(to, &subject, &html, &text).await
    }

    /// Send an RSVP confirmation or update receipt.
    pub async fn send_rsvp_confirmation(
        &self,
        household: &Household,
        event: &EventSettings,
        base_url: &str,
        is_update: bool,
    ) -> MailOutcome {
        if household.email.trim().is_empty() {
            return MailOutcome::Skipped;
        }
        let lang = household.language.as_str();
        let (subject, heading, lead, edit_hint, attending_lbl, declined_lbl) = match lang {
            "nl" => (
                if is_update {
                    format!("RSVP bijgewerkt - {}", event.title)
                } else {
                    format!("RSVP ontvangen - {}", event.title)
                },
                if is_update {
                    "Je RSVP is bijgewerkt"
                } else {
                    "Bedankt, we hebben je RSVP ontvangen"
                },
                "Hieronder staat een overzicht van wat we voor je hebben genoteerd:",
                "Wil je later iets aanpassen? Ga naar de uitnodiging en vraag via dit e-mailadres een 6-cijferige code aan.",
                "Aanwezig",
                "Kan helaas niet komen",
            ),
            "id" => (
                if is_update {
                    format!("RSVP diperbarui - {}", event.title)
                } else {
                    format!("RSVP diterima - {}", event.title)
                },
                if is_update {
                    "RSVP Anda telah diperbarui"
                } else {
                    "Terima kasih, RSVP Anda sudah kami terima"
                },
                "Berikut ringkasan balasan yang tercatat:",
                "Ingin mengubah balasan nanti? Kunjungi halaman undangan dan minta kode 6 digit ke email ini.",
                "Hadir",
                "Tidak dapat hadir",
            ),
            _ => (
                if is_update {
                    format!("RSVP updated - {}", event.title)
                } else {
                    format!("RSVP confirmed - {}", event.title)
                },
                if is_update {
                    "Your reply has been updated"
                } else {
                    "Thank you, your reply is recorded"
                },
                "Here is a summary of what we have noted for your party:",
                "Need to change something later? Return to the invitation and request a 6-digit code to this email address.",
                "Attending",
                "Unable to attend",
            ),
        };

        let (text_rows, html_rows) =
            format_confirmation_rows(&household.guests, attending_lbl, declined_lbl);

        let date_line = if event.date_display.trim().is_empty() {
            event.event_date.trim()
        } else {
            event.date_display.trim()
        };

        let text = format!(
            "{title}\n{date_line}\n\n{heading}\n\n{lead}\n\n{text_rows}\n{edit_hint}\n{base_url}\n",
            title = event.title
        );

        let body = format!(
            "<p style=\"margin:0 0 16px;line-height:1.6;\">{lead}</p>\
             <table role=\"presentation\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" style=\"border-top:2px solid #141311;margin:0 0 20px;\">{html_rows}</table>\
             <p style=\"margin:0 0 12px;font-size:13px;color:#524d45;line-height:1.6;\">{edit_hint}</p>\
             <p style=\"margin:0;\"><a href=\"{url}\" style=\"display:inline-block;padding:10px 18px;border:1px solid #141311;color:#141311;text-decoration:none;font-family:'Courier New',Courier,monospace;font-size:12px;text-transform:uppercase;letter-spacing:0.12em;\">{url_label}</a></p>",
            lead = html_escape(lead),
            html_rows = html_rows,
            edit_hint = html_escape(edit_hint),
            url = html_escape(base_url),
            url_label = html_escape(base_url),
        );

        let html = render_editorial_email(&event.title, date_line, heading, &body);
        self.dispatch(&household.email, &subject, &html, &text)
            .await
    }

    async fn dispatch(&self, to: &str, subject: &str, html: &str, text: &str) -> MailOutcome {
        let (Some(api_key), Some(from)) = (self.api_key.as_deref(), self.from.as_deref()) else {
            return MailOutcome::Skipped;
        };

        let clean_subject = sanitize_header_value(subject);
        let payload = ResendRequest {
            from,
            to: [to],
            reply_to: self.reply_to.as_deref(),
            subject: &clean_subject,
            html,
            text,
        };

        match self
            .client
            .post(&self.api_url)
            .bearer_auth(api_key)
            .json(&payload)
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => MailOutcome::Sent,
            Ok(resp) => {
                let status = resp.status();
                let body = read_capped_text(resp, MAX_RESEND_ERROR_BYTES).await;
                let snippet = sanitize_log_snippet(&body, MAX_LOGGED_ERROR_CHARS);
                log::warn!("resend API returned {status}: {snippet}");
                MailOutcome::Failed
            }
            Err(error) => {
                log::warn!("resend API request failed: {error}");
                MailOutcome::Failed
            }
        }
    }
}

fn render_otp_parts(code: &str, lang: &str, event: &EventSettings) -> (String, String, String) {
    let header_title = sanitize_header_value(&event.title);
    let (subject, heading, intro, expires_note, ignore_note) = match lang {
        "nl" => (
            format!("Jouw verificatiecode - {header_title}"),
            "Verificatiecode voor je RSVP",
            "Gebruik deze eenmalige code om je RSVP te bekijken of aan te passen:",
            "Deze code is 15 minuten geldig en kan eenmaal worden gebruikt.",
            "Heb je deze code niet aangevraagd? Dan kun je dit bericht veilig negeren.",
        ),
        "id" => (
            format!("Kode verifikasi Anda - {header_title}"),
            "Kode verifikasi RSVP Anda",
            "Gunakan kode sekali pakai ini untuk melihat atau mengubah RSVP Anda:",
            "Kode ini berlaku selama 15 menit dan hanya dapat digunakan satu kali.",
            "Jika Anda tidak meminta kode ini, silakan abaikan email ini.",
        ),
        _ => (
            format!("Your verification code - {header_title}"),
            "Your RSVP edit code",
            "Enter this one-time code to view or update your reply:",
            "This code expires in 15 minutes and can be used once.",
            "If you did not request this code, you can safely ignore this message.",
        ),
    };

    let text = format!(
        "{title}\n\n{heading}\n\n{intro}\n\n    {code}\n\n{expires_note}\n{ignore_note}\n",
        title = event.title
    );

    let html = render_editorial_email(
        &event.title,
        &event.edition_label,
        heading,
        &format!(
            "<p style=\"margin:0 0 20px;line-height:1.6;\">{intro}</p>\
             <div style=\"border:1px solid #141311;padding:20px 24px;background:#faf7f0;margin:0 0 20px;text-align:center;\">\
               <span style=\"font-family:'Courier New',Courier,monospace;font-size:32px;letter-spacing:0.35em;font-weight:700;color:#141311;\">{code}</span>\
             </div>\
             <p style=\"margin:0 0 8px;font-size:13px;color:#524d45;\">{expires_note}</p>\
             <p style=\"margin:0;font-size:13px;color:#524d45;\">{ignore_note}</p>",
            intro = html_escape(intro),
            code = html_escape(code),
            expires_note = html_escape(expires_note),
            ignore_note = html_escape(ignore_note),
        ),
    );

    (subject, html, text)
}

async fn read_capped_text(mut resp: reqwest::Response, max_bytes: usize) -> String {
    let mut out = Vec::new();
    while let Ok(Some(chunk)) = resp.chunk().await {
        let remaining = max_bytes.saturating_sub(out.len());
        if remaining == 0 {
            break;
        }
        let take = chunk.len().min(remaining);
        if let Some(slice) = chunk.get(..take) {
            out.extend_from_slice(slice);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn sanitize_header_value(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

fn sanitize_log_snippet(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(max_chars)
        .collect()
}

fn format_confirmation_rows(
    guests: &[crate::models::Guest],
    attending_lbl: &str,
    declined_lbl: &str,
) -> (String, String) {
    let mut text_rows = String::new();
    let mut html_rows = String::new();
    for guest in guests {
        let status_text = match guest.status.as_str() {
            "attending" => attending_lbl,
            "declined" => declined_lbl,
            _ => "Pending",
        };
        let mut diet_parts = guest.dietary_tags.clone();
        if !guest.dietary_notes.trim().is_empty() {
            diet_parts.push(guest.dietary_notes.trim().to_owned());
        }
        let diet_line = diet_parts.join(", ");
        let _ = write!(text_rows, "- {}: {}", guest.name, status_text);
        if !diet_line.is_empty() {
            let _ = write!(text_rows, " ({diet_line})");
        }
        text_rows.push('\n');

        let _ = write!(
            html_rows,
            "<tr>\
               <td style=\"padding:10px 0;border-bottom:1px solid #d7cfc2;font-weight:600;\">{name}</td>\
               <td style=\"padding:10px 0;border-bottom:1px solid #d7cfc2;text-align:right;font-family:'Courier New',Courier,monospace;font-size:12px;text-transform:uppercase;\">{status}</td>\
             </tr>",
            name = html_escape(&guest.name),
            status = html_escape(status_text),
        );
        if !diet_line.is_empty() {
            let _ = write!(
                html_rows,
                "<tr><td colspan=\"2\" style=\"padding:4px 0 10px;border-bottom:1px solid #d7cfc2;font-size:13px;color:#524d45;\">{diet}</td></tr>",
                diet = html_escape(&diet_line),
            );
        }
    }
    (text_rows, html_rows)
}

fn render_editorial_email(title: &str, meta: &str, heading: &str, inner_html: &str) -> String {
    format!(
        "<!doctype html>\
         <html><body style=\"margin:0;padding:32px 16px;background:#f4efe6;color:#141311;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif;\">\
           <div style=\"max-width:560px;margin:0 auto;background:#faf7f0;border:1px solid #141311;padding:32px;\">\
             <div style=\"font-family:'Courier New',Courier,monospace;font-size:11px;letter-spacing:0.18em;text-transform:uppercase;color:#b83a24;margin:0 0 10px;\">{meta}</div>\
             <div style=\"font-family:Georgia,'Times New Roman',serif;font-size:32px;line-height:1.1;margin:0 0 20px;padding-bottom:16px;border-bottom:2px solid #141311;\">{title}</div>\
             <h2 style=\"font-family:Georgia,'Times New Roman',serif;font-weight:400;font-size:22px;margin:0 0 14px;\">{heading}</h2>\
             {inner_html}\
           </div>\
         </body></html>",
        meta = html_escape(meta),
        title = html_escape(title),
        heading = html_escape(heading),
    )
}

fn html_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn otp_email_omits_code_from_subject_and_states_15_minute_expiry() {
        let settings = EventSettings {
            title: "Ada & Bram".to_owned(),
            ..EventSettings::default()
        };
        for (lang, expected_expiry) in [
            ("nl", "15 minuten"),
            ("id", "15 menit"),
            ("en", "15 minutes"),
        ] {
            let (subject, html, text) = render_otp_parts("482913", lang, &settings);
            assert!(!subject.contains("482913"));
            assert!(text.contains("482913"));
            assert!(text.contains(expected_expiry));
            assert!(html.contains("482913"));
            assert!(html.contains("Ada &amp; Bram"));
        }
    }

    #[test]
    fn strips_control_chars_from_subject_and_log_snippets() {
        assert_eq!(
            sanitize_header_value("Ada & Bram\r\nBcc: spy@example.test"),
            "Ada & BramBcc: spy@example.test"
        );
        assert_eq!(
            sanitize_log_snippet("line1\r\nline2\x07", 20),
            "line1  line2 "
        );
    }
}
