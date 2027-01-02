//! Process startup and shutdown: wiring, the task supervisor, signals.

pub mod demo_plugin;
pub mod dubbing_relay;
pub mod embedded_arr_wiring;
pub mod log_buffer;
pub mod p0_tasks;
mod qbit_tasks;
pub mod sources_wiring;
pub mod system;
pub mod tasks;
pub mod wiring;

/// Resolves when the process is asked to stop (Ctrl-C or, on Unix, SIGTERM).
pub async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "cannot listen for Ctrl-C");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "cannot listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
