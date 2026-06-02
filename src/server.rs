use rmcp::{
    ErrorData as McpError, ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{Implementation, ServerCapabilities, ServerInfo},
    schemars, tool, tool_handler, tool_router,
};
use serde::Deserialize;

use crate::github::GitHubClient;

#[derive(Clone)]
pub struct GitOrgServer {
    github: GitHubClient,
    tool_router: ToolRouter<Self>,
}

// --- Tool parameter types ---

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListReposParams {
    /// Filter to a specific GitHub organization
    #[schemars(description = "Filter to a specific GitHub organization name")]
    pub org: Option<String>,
    /// Sort order: stars, activity, name, or staleness
    #[schemars(description = "Sort order: 'stars', 'activity' (default), 'name', or 'staleness'")]
    pub sort: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FindStaleParams {
    /// Number of days without a push to consider a repo stale (default: 60)
    #[schemars(description = "Number of days without a push to consider a repo stale (default: 60)")]
    pub days: Option<i64>,
    /// Filter to a specific GitHub organization
    #[schemars(description = "Filter to a specific GitHub organization name")]
    pub org: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListIssuesParams {
    /// Filter to a specific GitHub organization
    #[schemars(description = "Filter to a specific GitHub organization name")]
    pub org: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetStatsParams {
    /// Filter to a specific GitHub organization
    #[schemars(description = "Filter to a specific GitHub organization name")]
    pub org: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetOverviewParams {
    /// Filter to a specific GitHub organization
    #[schemars(description = "Filter to a specific GitHub organization name")]
    pub org: Option<String>,
    /// Number of days without a push to consider a repo stale (default: 60)
    #[schemars(description = "Number of days without a push to consider a repo stale for the overview (default: 60)")]
    pub days: Option<i64>,
}

#[tool_router]
impl GitOrgServer {
    pub fn new(github: GitHubClient) -> Self {
        Self {
            github,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        name = "list_orgs",
        description = "List the authenticated user's GitHub organizations. Returns each org's name, description, and URL.",
        annotations(read_only_hint = true, destructive_hint = false, open_world_hint = true)
    )]
    async fn list_orgs(&self) -> Result<String, McpError> {
        self.github
            .get_org_summaries(None)
            .await
            .and_then(|orgs| {
                serde_json::to_string_pretty(&orgs)
                    .map_err(|e| format!("Failed to serialize results: {e}"))
            })
            .map_err(|e| McpError::internal_error(e, None))
    }

    #[tool(
        name = "list_repos",
        description = "List repositories across the user's GitHub organizations. Returns repo name, language, stars, forks, open issues, last push date, and status (active/stale/archived). Supports filtering by org and sorting by stars, activity, name, or staleness.",
        annotations(read_only_hint = true, destructive_hint = false, open_world_hint = true)
    )]
    async fn list_repos(
        &self,
        Parameters(params): Parameters<ListReposParams>,
    ) -> Result<String, McpError> {
        let sort_val = params.sort.as_deref().unwrap_or("activity");
        match sort_val {
            "stars" | "activity" | "name" | "staleness" => {}
            other => {
                return Err(McpError::invalid_params(
                    format!("Invalid sort value '{other}'. Must be one of: stars, activity, name, staleness"),
                    None,
                ));
            }
        }

        self.github
            .get_repo_summaries(params.org.as_deref(), Some(sort_val))
            .await
            .and_then(|repos| {
                serde_json::to_string_pretty(&repos)
                    .map_err(|e| format!("Failed to serialize results: {e}"))
            })
            .map_err(|e| McpError::internal_error(e, None))
    }

    #[tool(
        name = "find_stale",
        description = "Find repositories with no recent pushes (stale repos). Excludes archived repos. Returns repo name, last push date, days since last push, stars, and language. Sorted most stale first.",
        annotations(read_only_hint = true, destructive_hint = false, open_world_hint = true)
    )]
    async fn find_stale(
        &self,
        Parameters(params): Parameters<FindStaleParams>,
    ) -> Result<String, McpError> {
        let days = params.days.unwrap_or(60);
        if days < 1 {
            return Err(McpError::invalid_params(
                "days must be a positive number",
                None,
            ));
        }

        self.github
            .find_stale_repos(days, params.org.as_deref())
            .await
            .and_then(|repos| {
                serde_json::to_string_pretty(&repos)
                    .map_err(|e| format!("Failed to serialize results: {e}"))
            })
            .map_err(|e| McpError::internal_error(e, None))
    }

    #[tool(
        name = "list_issues",
        description = "List open issues across the user's GitHub organizations. Excludes pull requests and archived repos. Returns issue number, title, author, labels, and last updated date. Sorted most recently updated first.",
        annotations(read_only_hint = true, destructive_hint = false, open_world_hint = true)
    )]
    async fn list_issues(
        &self,
        Parameters(params): Parameters<ListIssuesParams>,
    ) -> Result<String, McpError> {
        self.github
            .get_all_issues(params.org.as_deref())
            .await
            .and_then(|issues| {
                serde_json::to_string_pretty(&issues)
                    .map_err(|e| format!("Failed to serialize results: {e}"))
            })
            .map_err(|e| McpError::internal_error(e, None))
    }

    #[tool(
        name = "get_stats",
        description = "Get aggregate statistics across the user's GitHub organizations. Returns total repos, stars, forks, open issues, language breakdown, and most-starred/most-forked repos.",
        annotations(read_only_hint = true, destructive_hint = false, open_world_hint = true)
    )]
    async fn get_stats(
        &self,
        Parameters(params): Parameters<GetStatsParams>,
    ) -> Result<String, McpError> {
        self.github
            .get_stats(params.org.as_deref())
            .await
            .and_then(|stats| {
                serde_json::to_string_pretty(&stats)
                    .map_err(|e| format!("Failed to serialize results: {e}"))
            })
            .map_err(|e| McpError::internal_error(e, None))
    }

    #[tool(
        name = "get_overview",
        description = "Get a full dashboard overview of the user's GitHub organizations. Combines statistics, recently active repos, stale repos, and recent issues into a single response. Use this for a comprehensive snapshot.",
        annotations(read_only_hint = true, destructive_hint = false, open_world_hint = true)
    )]
    async fn get_overview(
        &self,
        Parameters(params): Parameters<GetOverviewParams>,
    ) -> Result<String, McpError> {
        let days = params.days.unwrap_or(60);
        if days < 1 {
            return Err(McpError::invalid_params(
                "days must be a positive number",
                None,
            ));
        }

        self.github
            .get_overview(params.org.as_deref(), days)
            .await
            .and_then(|overview| {
                serde_json::to_string_pretty(&overview)
                    .map_err(|e| format!("Failed to serialize results: {e}"))
            })
            .map_err(|e| McpError::internal_error(e, None))
    }
}

#[tool_handler]
impl ServerHandler for GitOrgServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            instructions: Some(
                "gitorg-mcp provides read-only access to GitHub organization data. \
                 Use list_orgs to discover organizations, list_repos to browse repositories, \
                 find_stale to identify unmaintained repos, list_issues for open issues, \
                 get_stats for aggregate metrics, and get_overview for a full dashboard."
                    .to_string(),
            ),
            capabilities: ServerCapabilities::builder().enable_tools().build(),
            server_info: Implementation {
                name: "gitorg-mcp".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::GitHubClient;

    #[test]
    fn advertises_gitorg_mcp_identity() {
        let server = GitOrgServer::new(GitHubClient::new("test-token".to_string()));
        let info = server.get_info();
        assert_eq!(info.server_info.name, "gitorg-mcp");
        assert_eq!(info.server_info.version, env!("CARGO_PKG_VERSION"));
    }
}
