//! End-to-end integration tests for the stateless `soiree-public-invite`
//! router, mock `SoireeBackend`, Resend mock endpoint, cache fallback,
//! rate limiting, security headers, and strict zero-external-origin frontend.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    routing::post,
};
use http_body_util::BodyExt;
use jiff::Timestamp;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tower::ServiceExt;

use soiree_public_invite::{
    backend::{
        BackendLookupRequest, BackendOtpCreateRequest, BackendOtpVerifyRequest,
        BackendSubmitRsvpRequest, BackendUpdateRsvpRequest, CachedEvent, SoireeBackend,
    },
    config::Config,
    email::Mailer,
    error::AppError,
    handlers::HOST_SESSION_COOKIE_NAME,
    metrics,
    models::{
        EventDocument, EventSettings, FaqItem, Guest, Household, OtpIssueResult, OtpVerifyResult,
        ScheduleItem, SummaryCounts,
    },
    rate_limit::RateLimiter,
    router,
    state::{AppState, EdgeRateLimiters, Metrics},
    venue_map::VenueMapService,
};

struct MockBackend {
    fail_event: Mutex<bool>,
    rate_limit_otp: Mutex<bool>,
    event: Mutex<EventDocument>,
    households: Mutex<Vec<Household>>,
    otps: Mutex<BTreeMap<String, String>>,
    sessions: Mutex<BTreeMap<String, String>>,
}

impl MockBackend {
    fn new(event: EventDocument) -> Self {
        let initial_household = Household {
            id: "hh-1".to_owned(),
            label: "Family De Vries".to_owned(),
            invite_code: "ABCD-2345".to_owned(),
            invite_token: "tok-devries-secret".to_owned(),
            greeting: "Dear Jan and Sara".to_owned(),
            email: "jan@example.nl".to_owned(),
            language: "nl".to_owned(),
            max_guests: 3,
            invited_segments: vec!["ceremony".to_owned(), "lunch".to_owned()],
            song_request: String::new(),
            message: String::new(),
            responded_at: None,
            guests: vec![
                Guest {
                    id: "g-1".to_owned(),
                    position: 0,
                    name: "Jan de Vries".to_owned(),
                    status: "pending".to_owned(),
                    dietary_tags: vec![],
                    dietary_notes: String::new(),
                },
                Guest {
                    id: "g-2".to_owned(),
                    position: 1,
                    name: "Sara de Vries".to_owned(),
                    status: "pending".to_owned(),
                    dietary_tags: vec![],
                    dietary_notes: String::new(),
                },
            ],
        };
        Self {
            fail_event: Mutex::new(false),
            rate_limit_otp: Mutex::new(false),
            event: Mutex::new(event),
            households: Mutex::new(vec![initial_household]),
            otps: Mutex::new(BTreeMap::new()),
            sessions: Mutex::new(BTreeMap::new()),
        }
    }

    fn set_fail_event(&self, fail: bool) {
        *self.fail_event.lock().unwrap() = fail;
    }

    fn set_rate_limit_otp(&self, limited: bool) {
        *self.rate_limit_otp.lock().unwrap() = limited;
    }
}

#[async_trait]
impl SoireeBackend for MockBackend {
    async fn healthz(&self) -> Result<(), AppError> {
        if *self.fail_event.lock().unwrap() {
            return Err(AppError::Backend("down".to_owned()));
        }
        Ok(())
    }

    async fn get_event(&self) -> Result<EventDocument, AppError> {
        if *self.fail_event.lock().unwrap() {
            return Err(AppError::Backend("soiree restarting".to_owned()));
        }
        Ok(self.event.lock().unwrap().clone())
    }

    async fn lookup_invite(&self, req: &BackendLookupRequest) -> Result<Household, AppError> {
        let guard = self.households.lock().unwrap();
        let found = guard.iter().find(|h| {
            req.code.as_deref().is_some_and(|c| h.invite_code == c)
                || req.token.as_deref().is_some_and(|t| h.invite_token == t)
        });
        found.cloned().ok_or_else(|| {
            AppError::not_found(
                "invite_not_found",
                "We could not find an invitation with that code.",
            )
        })
    }

    async fn submit_rsvp(&self, req: &BackendSubmitRsvpRequest) -> Result<Household, AppError> {
        let mut guard = self.households.lock().unwrap();
        let Some(hh) = guard.iter_mut().find(|h| {
            req.invite_code
                .as_deref()
                .is_some_and(|c| h.invite_code == c)
                || req
                    .invite_token
                    .as_deref()
                    .is_some_and(|t| h.invite_token == t)
        }) else {
            return Err(AppError::not_found("invite_not_found", "Invite not found."));
        };
        if hh.responded_at.is_some() {
            return Err(AppError::conflict(
                "already_responded",
                "This invitation already has a reply. Request a 6-digit email code to edit it.",
            ));
        }
        hh.email.clone_from(&req.email);
        hh.language.clone_from(&req.language);
        hh.song_request.clone_from(&req.song_request);
        hh.message.clone_from(&req.message);
        hh.responded_at = Some(Timestamp::now());
        hh.guests = req
            .guests
            .iter()
            .enumerate()
            .map(|(idx, g)| Guest {
                id: g.id.clone().unwrap_or_else(|| format!("g-new-{idx}")),
                position: i32::try_from(idx).unwrap_or(0),
                name: g.name.clone(),
                status: g.status.clone(),
                dietary_tags: g.dietary_tags.clone(),
                dietary_notes: g.dietary_notes.clone(),
            })
            .collect();
        Ok(hh.clone())
    }

    async fn create_otp(&self, req: &BackendOtpCreateRequest) -> Result<OtpIssueResult, AppError> {
        if *self.rate_limit_otp.lock().unwrap() {
            return Err(AppError::too_many_requests(
                "rate_limited",
                "Backend per-email OTP limit reached.",
                Some(60),
            ));
        }
        let guard = self.households.lock().unwrap();
        let found = guard.iter().find(|h| {
            h.responded_at.is_some()
                && (req.email.as_deref().is_some_and(|e| h.email == e)
                    || req
                        .invite_token
                        .as_deref()
                        .is_some_and(|t| h.invite_token == t))
        });
        let Some(hh) = found else {
            return Ok(OtpIssueResult {
                issued: false,
                email: String::new(),
                code: String::new(),
                language: "en".to_owned(),
            });
        };
        self.otps
            .lock()
            .unwrap()
            .insert(hh.email.clone(), "482913".to_owned());
        Ok(OtpIssueResult {
            issued: true,
            email: hh.email.clone(),
            code: "482913".to_owned(),
            language: hh.language.clone(),
        })
    }

    async fn verify_otp(&self, req: &BackendOtpVerifyRequest) -> Result<OtpVerifyResult, AppError> {
        let guard = self.households.lock().unwrap();
        let found = guard.iter().find(|h| {
            req.email.as_deref().is_some_and(|e| h.email == e)
                || req
                    .invite_token
                    .as_deref()
                    .is_some_and(|t| h.invite_token == t)
        });
        let Some(hh) = found.cloned() else {
            return Err(AppError::unauthorized("invalid_otp", "Invalid code."));
        };
        let expected = self.otps.lock().unwrap().get(&hh.email).cloned();
        if expected.as_deref() != Some(req.code.as_str()) {
            return Err(AppError::unauthorized(
                "invalid_otp",
                "That verification code is invalid.",
            ));
        }
        self.otps.lock().unwrap().remove(&hh.email);
        let token = "sess-verified-token-01".to_owned();
        self.sessions
            .lock()
            .unwrap()
            .insert(token.clone(), hh.id.clone());
        Ok(OtpVerifyResult {
            session_token: token,
            ttl_seconds: 1800,
            household: hh,
        })
    }

    async fn get_session_household(
        &self,
        session_token: &str,
    ) -> Result<Option<Household>, AppError> {
        let Some(hh_id) = self.sessions.lock().unwrap().get(session_token).cloned() else {
            return Ok(None);
        };
        let guard = self.households.lock().unwrap();
        Ok(guard.iter().find(|h| h.id == hh_id).cloned())
    }

    async fn update_session_rsvp(
        &self,
        req: &BackendUpdateRsvpRequest,
    ) -> Result<Household, AppError> {
        let Some(hh_id) = self
            .sessions
            .lock()
            .unwrap()
            .get(&req.session_token)
            .cloned()
        else {
            return Err(AppError::unauthorized(
                "session_required",
                "Session expired.",
            ));
        };
        let mut guard = self.households.lock().unwrap();
        let Some(hh) = guard.iter_mut().find(|h| h.id == hh_id) else {
            return Err(AppError::not_found("invite_not_found", "Not found."));
        };
        hh.language.clone_from(&req.language);
        hh.song_request.clone_from(&req.song_request);
        hh.message.clone_from(&req.message);
        hh.guests = req
            .guests
            .iter()
            .enumerate()
            .map(|(idx, g)| Guest {
                id: g.id.clone().unwrap_or_else(|| format!("g-upd-{idx}")),
                position: i32::try_from(idx).unwrap_or(0),
                name: g.name.clone(),
                status: g.status.clone(),
                dietary_tags: g.dietary_tags.clone(),
                dietary_notes: g.dietary_notes.clone(),
            })
            .collect();
        Ok(hh.clone())
    }

    async fn logout_session(&self, session_token: &str) -> Result<(), AppError> {
        self.sessions.lock().unwrap().remove(session_token);
        Ok(())
    }

    async fn get_summary(&self) -> Result<SummaryCounts, AppError> {
        let guard = self.households.lock().unwrap();
        let mut summary = SummaryCounts {
            households_total: i64::try_from(guard.len()).unwrap_or(0),
            ..SummaryCounts::default()
        };
        for hh in guard.iter() {
            if hh.responded_at.is_some() {
                summary.households_responded += 1;
            }
            for g in &hh.guests {
                match g.status.as_str() {
                    "attending" => summary.guests_attending += 1,
                    "declined" => summary.guests_declined += 1,
                    _ => summary.guests_pending += 1,
                }
            }
        }
        Ok(summary)
    }
}

fn sample_event(with_date: bool) -> EventDocument {
    EventDocument {
        settings: EventSettings {
            title: "Ada & Bram".to_owned(),
            edition_label: "INVITATION · EDITION I".to_owned(),
            subtitle: "Ceremony and long table lunch.".to_owned(),
            story: "Join us for an afternoon celebration.".to_owned(),
            event_date: if with_date {
                "2027-09-18".to_owned()
            } else {
                String::new()
            },
            event_end_date: String::new(),
            date_display: if with_date {
                "18 September 2027".to_owned()
            } else {
                "Date to be announced".to_owned()
            },
            rsvp_deadline: "2027-08-01".to_owned(),
            venue_name: "The Old Foundry".to_owned(),
            venue_address: "14 Station Lane".to_owned(),
            venue_city: "Utrecht".to_owned(),
            venue_notes: "Bus 8 from Utrecht Centraal.".to_owned(),
            dress_code: "Festive".to_owned(),
            gift_note: "Your presence is enough.".to_owned(),
            contact_email: "rsvp@rsvp.example.test".to_owned(),
            default_language: "en".to_owned(),
            updated_at: Timestamp::now(),
        },
        schedule: vec![ScheduleItem {
            id: "s-1".to_owned(),
            position: 0,
            time_label: "13:00".to_owned(),
            title: "Ceremony".to_owned(),
            description: "Welcome drinks from 12:30.".to_owned(),
            location: "Main Hall".to_owned(),
        }],
        faq: vec![FaqItem {
            id: "f-1".to_owned(),
            position: 0,
            question: "How do we get there?".to_owned(),
            answer: "Train to Utrecht Centraal, then bus 8.".to_owned(),
        }],
    }
}

async fn start_mock_resend() -> (String, Arc<Mutex<Vec<Value>>>) {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let sent_clone = Arc::clone(&sent);
    let app = Router::new().route(
        "/emails",
        post(move |axum::Json(payload): axum::Json<Value>| {
            let sent_inner = Arc::clone(&sent_clone);
            async move {
                sent_inner.lock().unwrap().push(payload);
                (StatusCode::OK, axum::Json(json!({ "id": "re_msg_1" })))
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}/emails"), sent)
}

fn build_state_with_proxy(
    backend: Arc<dyn SoireeBackend>,
    resend_url: Option<String>,
    hide_public_details: bool,
    trust_proxy_headers: bool,
    cache_ttl: Duration,
    limiters: EdgeRateLimiters,
) -> AppState {
    let mut entries = BTreeMap::new();
    entries.insert(
        "SPI_BASE_URL".to_owned(),
        "https://rsvp.example.test".to_owned(),
    );
    entries.insert(
        "SPI_SOIREE_INTERNAL_URL".to_owned(),
        "http://127.0.0.1:8081".to_owned(),
    );
    entries.insert(
        "SPI_SOIREE_API_TOKEN".to_owned(),
        "super-secret-internal-token-1234".to_owned(),
    );
    if let Some(url) = resend_url {
        entries.insert("SPI_RESEND_API_KEY".to_owned(), "re_test_key".to_owned());
        entries.insert("SPI_RESEND_API_URL".to_owned(), url);
        entries.insert(
            "SPI_EMAIL_FROM".to_owned(),
            "Event RSVP <rsvp@rsvp.example.test>".to_owned(),
        );
    }
    if hide_public_details {
        entries.insert("SPI_HIDE_PUBLIC_DETAILS".to_owned(), "true".to_owned());
    }
    if trust_proxy_headers {
        entries.insert("SPI_TRUST_PROXY_HEADERS".to_owned(), "true".to_owned());
    }
    let config = Arc::new(Config::from_entries(&entries).unwrap());
    let mailer = Mailer::from_config(&config).unwrap();
    let venue_map =
        VenueMapService::with_endpoints("http://127.0.0.1:1/search", "http://127.0.0.1:1").unwrap();
    AppState {
        config,
        backend,
        event_cache: CachedEvent::new(cache_ttl),
        mailer,
        metrics: Arc::new(Metrics::default()),
        limiters: Arc::new(limiters),
        venue_map,
    }
}

fn build_state(
    backend: Arc<dyn SoireeBackend>,
    resend_url: Option<String>,
    hide_public_details: bool,
    cache_ttl: Duration,
    limiters: EdgeRateLimiters,
) -> AppState {
    build_state_with_proxy(
        backend,
        resend_url,
        hide_public_details,
        false,
        cache_ttl,
        limiters,
    )
}

async fn read_json(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

async fn post_json(app: &Router, uri: &str, body: &Value) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(uri)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn assert_lookup_and_submit(app: &Router, sent_emails: &Arc<Mutex<Vec<Value>>>) {
    let resp = post_json(app, "/api/v1/invite/lookup", &json!({"code": "abcd-2345"})).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get(header::CACHE_CONTROL).unwrap(),
        "no-store"
    );
    let body = read_json(resp).await;
    assert_eq!(body.get("already_responded"), Some(&json!(false)));
    assert_eq!(body.get("label"), Some(&json!("Family De Vries")));
    assert!(body.get("email").is_none());
    assert_eq!(
        body.get("guests").and_then(Value::as_array).unwrap().len(),
        2
    );

    // High-entropy `/i/<token>` link returns the household email before reply
    // so the RSVP form can prefill it.
    let resp = post_json(
        app,
        "/api/v1/invite/lookup",
        &json!({"token": "tok-devries-secret"}),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let token_body = read_json(resp).await;
    assert_eq!(token_body.get("already_responded"), Some(&json!(false)));
    assert_eq!(token_body.get("email"), Some(&json!("jan@example.nl")));

    let submit_payload = json!({
        "invite_code": "ABCD-2345",
        "email": "jan@example.nl",
        "language": "nl",
        "song_request": "We Got the Moves",
        "message": "Tot snel!",
        "guests": [
            { "id": "g-1", "name": "Jan de Vries", "status": "attending", "dietary_tags": ["vegetarian"], "dietary_notes": "No mushrooms" },
            { "id": "g-2", "name": "Sara de Vries", "status": "declined", "dietary_tags": [], "dietary_notes": "" }
        ]
    });
    let resp = post_json(app, "/api/v1/rsvp", &submit_payload).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let receipt = read_json(resp).await;
    assert_eq!(receipt.get("status"), Some(&json!("confirmed")));
    assert_eq!(receipt.get("attending_count"), Some(&json!(1)));
    assert_eq!(receipt.get("declined_count"), Some(&json!(1)));
    assert_eq!(receipt.get("email_sent"), Some(&json!(true)));
    assert_eq!(sent_emails.lock().unwrap().len(), 1);

    let resp = post_json(app, "/api/v1/invite/lookup", &json!({"code": "ABCD-2345"})).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let locked = read_json(resp).await;
    assert_eq!(locked.get("already_responded"), Some(&json!(true)));
    assert!(locked.get("guests").is_none());
    assert!(locked.get("email").is_none());
    assert_eq!(locked.get("masked_email"), Some(&json!("j***@example.nl")));

    // After the household replies, `/i/<token>` must stop returning the full email.
    let resp = post_json(
        app,
        "/api/v1/invite/lookup",
        &json!({"token": "tok-devries-secret"}),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let locked_token = read_json(resp).await;
    assert_eq!(locked_token.get("already_responded"), Some(&json!(true)));
    assert!(locked_token.get("email").is_none());
    assert_eq!(
        locked_token.get("masked_email"),
        Some(&json!("j***@example.nl"))
    );
}

async fn assert_otp_login(app: &Router, sent_emails: &Arc<Mutex<Vec<Value>>>) -> String {
    let resp = post_json(
        app,
        "/api/v1/otp/request",
        &json!({"email": "stranger@example.org"}),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(sent_emails.lock().unwrap().len(), 1);

    let resp = post_json(
        app,
        "/api/v1/otp/request",
        &json!({"email": "jan@example.nl", "language": "nl"}),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    // OTP email delivery is dispatched asynchronously behind a bounded semaphore.
    for _ in 0..50 {
        if sent_emails.lock().unwrap().len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    {
        let emails = sent_emails.lock().unwrap();
        assert_eq!(emails.len(), 2);
        let subj = emails
            .get(1)
            .and_then(|v| v.get("subject"))
            .and_then(Value::as_str)
            .unwrap();
        let text = emails
            .get(1)
            .and_then(|v| v.get("text"))
            .and_then(Value::as_str)
            .unwrap();
        // Code must stay out of the Subject header (notification/lock-screen leak).
        assert!(!subj.contains("482913"));
        assert!(text.contains("482913"));
        assert!(text.contains("15 minuten"));
    }

    let resp = post_json(
        app,
        "/api/v1/otp/verify",
        &json!({"email": "jan@example.nl", "code": "000000"}),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    let resp = post_json(
        app,
        "/api/v1/otp/verify",
        &json!({"email": "jan@example.nl", "code": "482913"}),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let cookie_header = resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    assert!(cookie_header.starts_with(&format!("{HOST_SESSION_COOKIE_NAME}=")));
    assert!(cookie_header.contains("HttpOnly"));
    assert!(cookie_header.contains("SameSite=Strict"));
    assert!(cookie_header.contains("Secure"));
    cookie_header.split(';').next().unwrap().to_owned()
}

async fn assert_session_edit_and_logout(
    app: &Router,
    cookie_pair: &str,
    sent_emails: &Arc<Mutex<Vec<Value>>>,
) {
    let update_payload = json!({
        "language": "nl",
        "song_request": "Hypa Hypa",
        "message": "Sara komt toch mee!",
        "guests": [
            { "id": "g-1", "name": "Jan de Vries", "status": "attending", "dietary_tags": ["vegetarian"], "dietary_notes": "" },
            { "id": "g-2", "name": "Sara de Vries", "status": "attending", "dietary_tags": ["halal"], "dietary_notes": "" }
        ]
    });
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/v1/rsvp/me")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, cookie_pair)
                .body(Body::from(update_payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let updated = read_json(resp).await;
    assert_eq!(updated.get("status"), Some(&json!("updated")));
    assert_eq!(updated.get("attending_count"), Some(&json!(2)));
    assert_eq!(sent_emails.lock().unwrap().len(), 3);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/rsvp/logout")
                .header(header::COOKIE, cookie_pair)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v1/rsvp/me")
                .header(header::COOKIE, cookie_pair)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn full_rsvp_and_passwordless_otp_edit_lifecycle() {
    let (resend_url, sent_emails) = start_mock_resend().await;
    let backend = Arc::new(MockBackend::new(sample_event(true)));
    let state = build_state(
        backend,
        Some(resend_url),
        false,
        Duration::from_secs(30),
        EdgeRateLimiters::default(),
    );
    let app = router::app(state.clone());

    assert_lookup_and_submit(&app, &sent_emails).await;
    let cookie_pair = assert_otp_login(&app, &sent_emails).await;
    assert_session_edit_and_logout(&app, &cookie_pair, &sent_emails).await;

    let metrics_app = metrics::metrics_router(state);
    let resp = metrics_app
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let text = String::from_utf8(
        resp.into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(text.contains("spi_rsvp_submissions_total{kind=\"initial\"} 1"));
    assert!(text.contains("spi_rsvp_submissions_total{kind=\"update\"} 1"));
    assert!(text.contains("spi_guests{status=\"attending\"} 2"));
    assert!(text.contains("spi_otp_verifications_total{result=\"ok\"} 1"));
}

#[tokio::test]
async fn event_cache_serves_stale_copy_during_backend_blip_and_ics_respects_no_date() {
    let backend = Arc::new(MockBackend::new(sample_event(false)));
    let state = build_state(
        backend.clone(),
        None,
        false,
        Duration::from_millis(10),
        EdgeRateLimiters::default(),
    );
    let app = router::app(state);

    // Populate cache
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/event")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = read_json(resp).await;
    assert_eq!(body.pointer("/capabilities/has_date"), Some(&json!(false)));

    // Without an event date, /event.ics returns 404
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/event.ics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // Expire TTL and simulate backend restart; cached copy is served stale
    tokio::time::sleep(Duration::from_millis(20)).await;
    backend.set_fail_event(true);
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/event")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // Meanwhile /readyz reports 503 because backend healthz is down
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/readyz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn edge_rate_limiter_enforces_429_and_retry_after() {
    let backend = Arc::new(MockBackend::new(sample_event(true)));
    let limiters = EdgeRateLimiters {
        lookup: RateLimiter::new(Duration::from_secs(60), 2),
        rsvp: RateLimiter::new(Duration::from_secs(60), 2),
        otp: RateLimiter::new(Duration::from_secs(60), 2),
    };
    let state = build_state(backend, None, false, Duration::from_secs(30), limiters);
    let app = router::app(state);

    for _ in 0..2 {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/invite/lookup")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"code":"ABCD-2345"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/invite/lookup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"code":"ABCD-2345"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(resp.headers().contains_key(header::RETRY_AFTER));
}

#[tokio::test]
async fn strict_csp_assets_and_zero_external_origins() {
    let backend = Arc::new(MockBackend::new(sample_event(true)));
    let state = build_state(
        backend,
        None,
        true,
        Duration::from_secs(30),
        EdgeRateLimiters::default(),
    );
    let app = router::app(state);

    // Index page serves embedded HTML with strict CSP and no external URLs
    let resp = app
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let csp = resp
        .headers()
        .get(header::CONTENT_SECURITY_POLICY)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(csp.contains("default-src 'none'"));
    assert!(!csp.contains("unsafe-inline"));
    let html = String::from_utf8(
        resp.into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(!html.contains("http://"));
    assert!(!html.contains("https://"));
    assert!(!html.contains("style=\""));

    // Embedded CSS and WOFF2 font load cleanly
    for path in [
        "/assets/styles.css",
        "/assets/app.js",
        "/assets/fonts/instrument-serif-400.woff2",
    ] {
        let resp = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "asset missing: {path}");
    }

    // Path traversal rejected
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/../Cargo.toml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // Hidden details mode redacts public venue fields and blocks /event.ics
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/event")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let ev = read_json(resp).await;
    assert_eq!(
        ev.pointer("/capabilities/details_redacted"),
        Some(&json!(true))
    );
    assert_eq!(ev.pointer("/event/settings/venue_name"), Some(&json!("")));
    assert_eq!(
        ev.pointer("/event/settings/venue_address"),
        Some(&json!(""))
    );
    assert_eq!(ev.pointer("/event/settings/venue_city"), Some(&json!("")));
    assert_eq!(
        ev.pointer("/event/settings/contact_email"),
        Some(&json!(""))
    );

    let resp = app
        .oneshot(
            Request::builder()
                .uri("/event.ics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn rate_limiter_ignores_spoofed_leftmost_xff_and_collapses_ipv6_slash_64() {
    let backend = Arc::new(MockBackend::new(sample_event(true)));
    let limiters = EdgeRateLimiters {
        lookup: RateLimiter::new(Duration::from_secs(60), 2),
        rsvp: RateLimiter::new(Duration::from_secs(60), 2),
        otp: RateLimiter::new(Duration::from_secs(60), 2),
    };
    let state = build_state_with_proxy(
        backend,
        None,
        false,
        true,
        Duration::from_secs(30),
        limiters,
    );
    let app = router::app(state);

    // Rotating the attacker-controlled leftmost X-Forwarded-For value must NOT
    // bypass the limiter when the rightmost proxy-appended peer IP stays fixed.
    for fake_left in ["198.51.100.1", "198.51.100.2"] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/invite/lookup")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-forwarded-for", format!("{fake_left}, 203.0.113.55"))
                    .body(Body::from(r#"{"code":"ABCD-2345"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/invite/lookup")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-forwarded-for", "198.51.100.99, 203.0.113.55")
                .body(Body::from(r#"{"code":"ABCD-2345"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);

    // Distinct host IDs inside the same IPv6 /64 share one rate-limit bucket.
    for v6 in ["2001:db8:cafe:1::1", "2001:db8:cafe:1::42"] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/invite/lookup")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-real-ip", v6)
                    .body(Body::from(r#"{"code":"ABCD-2345"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/invite/lookup")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-real-ip", "2001:db8:cafe:1:ffff::9")
                .body(Body::from(r#"{"code":"ABCD-2345"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn otp_request_suppresses_backend_429_to_prevent_email_enumeration() {
    let (resend_url, _sent_emails) = start_mock_resend().await;
    let backend = Arc::new(MockBackend::new(sample_event(true)));
    backend.set_rate_limit_otp(true);
    let state = build_state(
        backend,
        Some(resend_url),
        false,
        Duration::from_secs(30),
        EdgeRateLimiters::default(),
    );
    let app = router::app(state);

    let resp = post_json(
        &app,
        "/api/v1/otp/request",
        &json!({"email": "jan@example.nl"}),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let body = read_json(resp).await;
    assert_eq!(body.get("accepted"), Some(&json!(true)));
}

#[tokio::test]
async fn csrf_guard_blocks_cross_origin_and_cross_subdomain_writes() {
    let backend = Arc::new(MockBackend::new(sample_event(true)));
    let state = build_state(
        backend,
        None,
        false,
        Duration::from_secs(30),
        EdgeRateLimiters::default(),
    );
    let app = router::app(state);

    // Cross-site Sec-Fetch-Site rejected
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/rsvp/logout")
                .header("sec-fetch-site", "cross-site")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // Sibling subdomain Origin rejected (same-site is NOT same-origin)
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/rsvp/logout")
                .header("sec-fetch-site", "same-site")
                .header(header::ORIGIN, "https://evil.rsvp.example.test")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // Exact matching Origin + same-origin succeeds
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/rsvp/logout")
                .header("sec-fetch-site", "same-origin")
                .header(header::ORIGIN, "https://rsvp.example.test")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn body_limit_rejects_oversized_payloads_and_headers_include_hsts_corp_xfo() {
    let backend = Arc::new(MockBackend::new(sample_event(true)));
    let state = build_state(
        backend,
        None,
        false,
        Duration::from_secs(30),
        EdgeRateLimiters::default(),
    );
    let app = router::app(state);

    let resp = app
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let headers = resp.headers();
    assert_eq!(headers.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
    assert_eq!(
        headers.get("cross-origin-resource-policy").unwrap(),
        "same-origin"
    );
    assert!(
        headers
            .get(header::STRICT_TRANSPORT_SECURITY)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("max-age=31536000")
    );
    assert!(
        headers
            .get(header::CONTENT_SECURITY_POLICY)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("object-src 'none'")
    );

    let huge = vec![b'a'; 70 * 1024];
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/invite/lookup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(huge))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn hidden_details_redacts_responded_lookup_without_session() {
    let backend = Arc::new(MockBackend::new(sample_event(true)));
    let state = build_state(
        backend,
        None,
        true,
        Duration::from_secs(30),
        EdgeRateLimiters::default(),
    );
    let app = router::app(state);

    // Submit initial RSVP
    let submit_payload = json!({
        "invite_code": "ABCD-2345",
        "email": "jan@example.nl",
        "language": "nl",
        "guests": [
            { "id": "g-1", "name": "Jan de Vries", "status": "attending", "dietary_tags": [], "dietary_notes": "" }
        ]
    });
    let resp = post_json(&app, "/api/v1/rsvp", &submit_payload).await;
    assert_eq!(resp.status(), StatusCode::OK);

    // Subsequent unauthenticated lookup must also redact event details
    let resp = post_json(&app, "/api/v1/invite/lookup", &json!({"code": "ABCD-2345"})).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = read_json(resp).await;
    assert_eq!(body.get("already_responded"), Some(&json!(true)));
    assert_eq!(body.pointer("/event/settings/venue_name"), Some(&json!("")));
    assert_eq!(
        body.pointer("/event/settings/venue_address"),
        Some(&json!(""))
    );
    assert_eq!(
        body.pointer("/event/schedule")
            .and_then(Value::as_array)
            .map(Vec::len),
        Some(0)
    );
}

async fn spawn_mock_osm() -> (
    std::net::SocketAddr,
    Arc<std::sync::atomic::AtomicUsize>,
    Arc<std::sync::atomic::AtomicUsize>,
) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let geocode_hits = Arc::new(AtomicUsize::new(0));
    let tile_hits = Arc::new(AtomicUsize::new(0));
    let g_hits = Arc::clone(&geocode_hits);
    let t_hits = Arc::clone(&tile_hits);

    let png_bytes: &'static [u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";
    let mock_osm = Router::new()
        .route(
            "/search",
            axum::routing::get(move || {
                let g_hits = Arc::clone(&g_hits);
                async move {
                    g_hits.fetch_add(1, Ordering::SeqCst);
                    axum::Json(json!([{ "lat": "52.0905522", "lon": "5.1101284" }]))
                }
            }),
        )
        .route(
            "/{z}/{x}/{y}",
            axum::routing::get(move || {
                let t_hits = Arc::clone(&t_hits);
                async move {
                    t_hits.fetch_add(1, Ordering::SeqCst);
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "image/png")],
                        png_bytes,
                    )
                }
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, mock_osm).await.unwrap();
    });
    (addr, geocode_hits, tile_hits)
}

#[tokio::test]
async fn venue_map_proxies_and_caches_and_respects_redaction() {
    use std::sync::atomic::Ordering;

    let (addr, geocode_hits, tile_hits) = spawn_mock_osm().await;

    let backend = Arc::new(MockBackend::new(sample_event(true)));
    let mut state = build_state(
        backend.clone(),
        None,
        false,
        Duration::from_mins(1),
        EdgeRateLimiters::default(),
    );
    state.venue_map =
        VenueMapService::with_endpoints(format!("http://{addr}/search"), format!("http://{addr}"))
            .unwrap();
    let app = router::app(state);

    // Two metadata calls share one geocode fetch.
    let r1 = app
        .clone()
        .oneshot(
            Request::get("/api/v1/venue-map")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r1.status(), StatusCode::OK);
    let meta = read_json(r1).await;
    assert_eq!(meta.get("zoom"), Some(&json!(16)));
    assert!(
        meta.get("osm_url")
            .and_then(Value::as_str)
            .is_some_and(|u| u.contains("mlat=52.09055") && u.contains("mlon=5.11013"))
    );
    let r2 = app
        .clone()
        .oneshot(
            Request::get("/api/v1/venue-map")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r2.status(), StatusCode::OK);
    assert_eq!(geocode_hits.load(Ordering::SeqCst), 1);

    // Two tile calls share one upstream fetch.
    for _ in 0..2 {
        let tr = app
            .clone()
            .oneshot(
                Request::get("/api/v1/venue-map/tile/4")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(tr.status(), StatusCode::OK);
        assert_eq!(
            tr.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("image/png")
        );
        let bytes = tr.into_body().collect().await.unwrap().to_bytes();
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    }
    assert_eq!(tile_hits.load(Ordering::SeqCst), 1);

    // Out-of-range index returns 404.
    let bad = app
        .oneshot(
            Request::get("/api/v1/venue-map/tile/9")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn venue_map_hidden_when_details_redacted() {
    use std::sync::atomic::Ordering;

    let (addr, geocode_hits, _tile_hits) = spawn_mock_osm().await;
    let backend = Arc::new(MockBackend::new(sample_event(true)));
    let mut hidden_state = build_state(
        backend,
        None,
        true,
        Duration::from_mins(1),
        EdgeRateLimiters::default(),
    );
    hidden_state.venue_map =
        VenueMapService::with_endpoints(format!("http://{addr}/search"), format!("http://{addr}"))
            .unwrap();
    let hidden_app = router::app(hidden_state);
    let hr = hidden_app
        .clone()
        .oneshot(
            Request::get("/api/v1/venue-map")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(hr.status(), StatusCode::NOT_FOUND);
    let ht = hidden_app
        .oneshot(
            Request::get("/api/v1/venue-map/tile/4")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ht.status(), StatusCode::NOT_FOUND);
    assert_eq!(geocode_hits.load(Ordering::SeqCst), 0);
}
