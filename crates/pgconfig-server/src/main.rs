//! `pgconfig-server`: serves the pgconfig API.

use std::net::{Ipv4Addr, SocketAddr};

use clap::Parser;
use pgconfig_server::Config;
use pgconfig_server::logging::{LogFormat, SERVICE_NAME, init_logging};
use tokio::net::TcpListener;

#[derive(Parser)]
#[command(name = "pgconfig-server", about = "Serves the pgconfig API")]
struct Args {
    /// Listen port
    #[arg(long, env = "PORT", default_value_t = 3000)]
    port: u16,

    /// Browser origins that may call /mcp, separated by commas. Native clients
    /// send no Origin and are always accepted
    #[arg(
        long = "mcp-allowed-origins",
        env = "PGCONFIG_MCP_ALLOWED_ORIGINS",
        value_delimiter = ',',
        default_values_t = Config::default().mcp_allowed_origins
    )]
    mcp_allowed_origins: Vec<String>,

    /// Log output format
    #[arg(
        long = "log-format",
        env = "PGCONFIG_LOG_FORMAT",
        value_enum,
        default_value_t = LogFormat::Json
    )]
    log_format: LogFormat,
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let args = Args::parse();
    init_logging(args.log_format);

    let address = SocketAddr::from((Ipv4Addr::UNSPECIFIED, args.port));
    let listener = TcpListener::bind(address).await?;
    tracing::info!(
        "service.name" = SERVICE_NAME,
        version = %pgconfig::build::pretty(),
        %address,
        log_format = args.log_format.as_str(),
        "pgconfig-server started"
    );

    let config = Config {
        mcp_allowed_origins: args.mcp_allowed_origins,
    };
    axum::serve(listener, pgconfig_server::app_with(config))
        .with_graceful_shutdown(shutdown())
        .await
}

/// Resolves on Ctrl-C, and on SIGTERM where the platform has it, so a
/// container stop finishes the requests in flight.
async fn shutdown() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
}
