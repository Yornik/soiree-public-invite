//! Entry point: parse environment config, initialize the private `soiree`
//! `:8081` HTTP client and Resend mailer, then serve the public HTTP app and
//! internal Prometheus metrics listener.

use std::{net::SocketAddr, process::ExitCode, sync::Arc};

use tokio::{net::TcpListener, signal};

use soiree_public_invite::{
    backend::{CachedEvent, HttpSoireeBackend, SoireeBackend},
    config::Config,
    email::Mailer,
    metrics, router,
    state::{AppState, EdgeRateLimiters, Metrics},
    venue_map::VenueMapService,
};

#[tokio::main]
async fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let config = match Config::from_env() {
        Ok(cfg) => Arc::new(cfg),
        Err(errors) => {
            for err in errors {
                log::error!("config error: {err}");
            }
            return ExitCode::FAILURE;
        }
    };

    let metrics_store = Arc::new(Metrics::default());

    let backend: Arc<dyn SoireeBackend> =
        match HttpSoireeBackend::from_config(&config, Arc::clone(&metrics_store)) {
            Ok(client) => Arc::new(client),
            Err(error) => {
                log::error!("failed to initialize soiree HTTP client: {error}");
                return ExitCode::FAILURE;
            }
        };

    let mailer = match Mailer::from_config(&config) {
        Ok(m) => m,
        Err(error) => {
            log::error!("failed to initialize Resend HTTP client: {error}");
            return ExitCode::FAILURE;
        }
    };
    if !mailer.is_enabled() {
        log::warn!(
            "SPI_RESEND_API_KEY is not set; outbound confirmation and OTP edit emails are disabled"
        );
    }

    let venue_map = match VenueMapService::new() {
        Ok(m) => m,
        Err(error) => {
            log::error!("failed to initialize venue map HTTP client: {error}");
            return ExitCode::FAILURE;
        }
    };

    let state = AppState {
        event_cache: CachedEvent::new(config.event_cache_ttl),
        config: Arc::clone(&config),
        backend,
        mailer,
        metrics: metrics_store,
        limiters: Arc::new(EdgeRateLimiters::default()),
        venue_map,
    };

    let public_listener = match TcpListener::bind(config.listen_addr).await {
        Ok(l) => l,
        Err(error) => {
            log::error!(
                "failed to bind SPI_LISTEN_ADDR ({}): {error}",
                config.listen_addr
            );
            return ExitCode::FAILURE;
        }
    };
    let metrics_listener = match TcpListener::bind(config.metrics_addr).await {
        Ok(l) => l,
        Err(error) => {
            log::error!(
                "failed to bind SPI_METRICS_ADDR ({}): {error}",
                config.metrics_addr
            );
            return ExitCode::FAILURE;
        }
    };

    log::info!(
        "soiree-public-invite v{} listening on {} (metrics on {})",
        env!("CARGO_PKG_VERSION"),
        config.listen_addr,
        config.metrics_addr
    );

    let public_app = router::app(state.clone());
    let metrics_app = metrics::metrics_router(state);

    let public_server = axum::serve(
        public_listener,
        public_app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal());
    let metrics_server =
        axum::serve(metrics_listener, metrics_app).with_graceful_shutdown(shutdown_signal());

    match tokio::try_join!(public_server, metrics_server) {
        Ok(_) => {
            log::info!("shutdown complete");
            ExitCode::SUCCESS
        }
        Err(error) => {
            log::error!("server exited with error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
            let _ = sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
