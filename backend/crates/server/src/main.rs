//! Binary entry point: reads the environment, builds the application and serves it.

use std::{net::SocketAddr, time::Duration};

#[cfg(not(target_env = "msvc"))]
#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

use flasharr_server::{
    bootstrap::{log_buffer::LogBuffer, shutdown_signal, wiring},
    build_info,
    config::ServerConfig,
};
use tokio::net::TcpListener;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

/// How long background tasks get to stop after the server stops accepting requests.
const TASK_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(10);

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .with(LogBuffer::global().layer())
        .init();

    let config = ServerConfig::from_env()?;
    let app = wiring::build(&config).await?;
    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    let listener = TcpListener::bind(addr).await?;
    tracing::info!(
        %addr,
        data_dir = %config.data_dir.display(),
        static_dir = %config.static_dir.display(),
        version = build_info::VERSION,
        commit = build_info::COMMIT.as_str(),
        "flasharr listening"
    );

    let supervisor = app.supervisor;
    let trigger = supervisor.clone();
    // The peer address feeds login throttling (B-SEC-08).
    let service = app
        .router
        .into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, service)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            tracing::info!("shutdown requested");
            trigger.begin_shutdown();
        })
        .await?;
    supervisor.shutdown(TASK_SHUTDOWN_TIMEOUT).await;
    tracing::info!("flasharr stopped");
    Ok(())
}
