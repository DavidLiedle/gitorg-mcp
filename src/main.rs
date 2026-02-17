mod config;
mod github;
mod server;

use rmcp::{ServiceExt, transport::stdio};
use tracing_subscriber::{self, EnvFilter};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Log to stderr so stdout stays clean for MCP JSON-RPC
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive(tracing::Level::WARN.into()))
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    let token = config::load_token().map_err(|e| {
        eprintln!("Error: {e}");
        e
    })?;

    let github = github::GitHubClient::new(token);
    let server = server::GitOrgServer::new(github);

    tracing::info!("Starting gitorg-mcp server");

    let service = server.serve(stdio()).await.inspect_err(|e| {
        tracing::error!("Server error: {e:?}");
    })?;

    service.waiting().await?;
    Ok(())
}
