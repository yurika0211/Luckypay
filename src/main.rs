mod config;
mod epay;
mod handlers;
mod pages;
mod store;

use std::{net::SocketAddr, sync::Arc, time::Duration};

use anyhow::Context;
use axum::{
    Router,
    routing::{get, post},
};
use config::AppConfig;
use handlers::AppState;
use sqlx::sqlite::SqlitePoolOptions;
use tower_http::trace::TraceLayer;
use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "luckypay=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = Arc::new(AppConfig::from_env()?);
    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect(&config.database_url)
        .await
        .with_context(|| format!("connect sqlite database {}", config.database_url))?;
    store::migrate(&pool).await?;

    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(config.notify_timeout_secs))
        .user_agent(format!("luckypay/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .context("build HTTP client")?;

    let bind_addr: SocketAddr = config.bind.parse().context("parse LUCKYPAY_BIND")?;
    let state = AppState {
        config: config.clone(),
        pool,
        http,
    };

    let app = Router::new()
        .route("/", get(handlers::dashboard))
        .route("/healthz", get(handlers::healthz))
        .route(
            "/assets/luckypay_frontend.wasm",
            get(handlers::frontend_wasm),
        )
        .route(
            "/submit.php",
            get(handlers::submit_get).post(handlers::submit_post),
        )
        .route(
            "/mapi.php",
            get(handlers::submit_get).post(handlers::submit_post),
        )
        .route(
            "/api.php",
            get(handlers::merchant_api_get).post(handlers::merchant_api_post),
        )
        .route("/checkout/{trade_no}", get(handlers::checkout))
        .route("/checkout/{trade_no}/pay", post(handlers::checkout_pay))
        .route("/admin/config", get(handlers::admin_config))
        .route("/admin/orders", get(handlers::admin_orders))
        .route(
            "/admin/orders/{trade_no}/mark-paid",
            post(handlers::admin_mark_paid),
        )
        .route(
            "/admin/orders/{trade_no}/notify",
            post(handlers::admin_resend_notify),
        )
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(bind_addr)
        .await
        .with_context(|| format!("bind {}", bind_addr))?;

    tracing::info!(
        bind = %bind_addr,
        pid = %config.pid,
        mode = %config.checkout_mode.as_str(),
        "luckypay started"
    );

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .context("serve luckypay")?;

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
