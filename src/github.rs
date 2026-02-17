use chrono::{DateTime, Utc};
use reqwest::header::{ACCEPT, AUTHORIZATION, USER_AGENT};
use serde::{Deserialize, Serialize};

const GITHUB_API: &str = "https://api.github.com";

#[derive(Clone)]
pub struct GitHubClient {
    client: reqwest::Client,
    token: String,
}

// --- API response types ---

#[derive(Debug, Deserialize)]
pub struct Organization {
    pub login: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Repository {
    pub name: String,
    pub language: Option<String>,
    pub stargazers_count: u32,
    pub forks_count: u32,
    pub open_issues_count: u32,
    pub archived: bool,
    pub pushed_at: Option<DateTime<Utc>>,
    pub html_url: String,
}

#[derive(Debug, Deserialize)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub user: Option<IssueUser>,
    pub labels: Vec<IssueLabel>,
    pub updated_at: DateTime<Utc>,
    pub pull_request: Option<serde_json::Value>,
    pub html_url: String,
}

#[derive(Debug, Deserialize)]
pub struct IssueUser {
    pub login: String,
}

#[derive(Debug, Deserialize)]
pub struct IssueLabel {
    pub name: String,
}

// --- Output types for MCP tool results ---

#[derive(Debug, Serialize)]
pub struct OrgSummary {
    pub name: String,
    pub description: String,
    pub url: String,
}

#[derive(Debug, Serialize)]
pub struct RepoSummary {
    pub org: String,
    pub name: String,
    pub language: String,
    pub stars: u32,
    pub forks: u32,
    pub open_issues: u32,
    pub last_push: String,
    pub days_since_push: i64,
    pub status: String,
    pub url: String,
}

#[derive(Debug, Serialize)]
pub struct StaleRepo {
    pub org: String,
    pub name: String,
    pub last_push: String,
    pub days_stale: i64,
    pub stars: u32,
    pub language: String,
    pub url: String,
}

#[derive(Debug, Serialize)]
pub struct IssueSummary {
    pub org: String,
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub author: String,
    pub labels: String,
    pub updated: String,
    pub url: String,
}

#[derive(Debug, Serialize)]
pub struct OrgStats {
    pub total_repos: usize,
    pub total_stars: u32,
    pub total_forks: u32,
    pub total_open_issues: u32,
    pub languages: Vec<LanguageCount>,
    pub most_starred: Option<RepoRef>,
    pub most_forked: Option<RepoRef>,
}

#[derive(Debug, Serialize)]
pub struct LanguageCount {
    pub language: String,
    pub count: usize,
}

#[derive(Debug, Serialize)]
pub struct RepoRef {
    pub org: String,
    pub name: String,
    pub count: u32,
}

#[derive(Debug, Serialize)]
pub struct OverviewData {
    pub total_repos: usize,
    pub total_stars: u32,
    pub total_forks: u32,
    pub total_open_issues: u32,
    pub top_languages: Vec<LanguageCount>,
    pub recently_active: Vec<RepoSummary>,
    pub stale_repos: Vec<StaleRepo>,
    pub recent_issues: Vec<IssueSummary>,
}

impl GitHubClient {
    pub fn new(token: String) -> Self {
        let client = reqwest::Client::new();
        Self { client, token }
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<T, String> {
        let resp = self
            .client
            .get(url)
            .header(AUTHORIZATION, format!("Bearer {}", self.token))
            .header(ACCEPT, "application/vnd.github+json")
            .header(USER_AGENT, "gitorg-mcp/0.1.0")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
            .map_err(|e| format!("HTTP request failed: {e}"))?;

        let status = resp.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(
                "GitHub API returned 401 Unauthorized. Your token may be invalid or expired. \
                 Check GITHUB_TOKEN env var or ~/.config/gitorg/config.toml"
                    .to_string(),
            );
        }
        if status == reqwest::StatusCode::FORBIDDEN {
            let body = resp.text().await.unwrap_or_default();
            if body.contains("rate limit") {
                return Err(
                    "GitHub API rate limit exceeded. Wait a few minutes and try again.".to_string(),
                );
            }
            return Err(format!(
                "GitHub API returned 403 Forbidden. Your token may lack required scopes (read:org, repo). Response: {body}"
            ));
        }
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("GitHub API returned {status}: {body}"));
        }

        resp.json::<T>()
            .await
            .map_err(|e| format!("Failed to parse GitHub API response: {e}"))
    }

    async fn get_paginated<T: serde::de::DeserializeOwned>(
        &self,
        base_url: &str,
    ) -> Result<Vec<T>, String> {
        let mut all = Vec::new();
        let separator = if base_url.contains('?') { '&' } else { '?' };
        let mut page = 1u32;
        loop {
            let url = format!("{base_url}{separator}per_page=100&page={page}");
            let items: Vec<T> = self.get(&url).await?;
            if items.is_empty() {
                break;
            }
            all.extend(items);
            page += 1;
        }
        Ok(all)
    }

    pub async fn list_user_orgs(&self) -> Result<Vec<Organization>, String> {
        self.get_paginated(&format!("{GITHUB_API}/user/orgs"))
            .await
    }

    pub async fn list_org_repos(&self, org: &str) -> Result<Vec<Repository>, String> {
        self.get_paginated(&format!("{GITHUB_API}/orgs/{org}/repos?type=all"))
            .await
    }

    pub async fn list_repo_issues(
        &self,
        owner: &str,
        repo: &str,
    ) -> Result<Vec<Issue>, String> {
        self.get_paginated(&format!(
            "{GITHUB_API}/repos/{owner}/{repo}/issues?state=open"
        ))
        .await
    }

    /// Resolve which orgs to query: explicit filter > config defaults > all user orgs
    pub async fn resolve_orgs(&self, org_filter: Option<&str>) -> Result<Vec<String>, String> {
        if let Some(org) = org_filter {
            return Ok(vec![org.to_string()]);
        }
        if let Some(defaults) = crate::config::load_default_orgs() {
            return Ok(defaults);
        }
        let orgs = self.list_user_orgs().await?;
        Ok(orgs.into_iter().map(|o| o.login).collect())
    }

    // --- High-level operations ---

    pub async fn get_org_summaries(
        &self,
        org_filter: Option<&str>,
    ) -> Result<Vec<OrgSummary>, String> {
        let org_names = self.resolve_orgs(org_filter).await?;
        // If we have an explicit filter, just return it with basic info
        // Otherwise we already fetched org details
        if org_filter.is_some() {
            return Ok(org_names
                .into_iter()
                .map(|name| OrgSummary {
                    url: format!("https://github.com/{name}"),
                    description: String::new(),
                    name,
                })
                .collect());
        }
        let orgs = self.list_user_orgs().await?;
        Ok(orgs
            .into_iter()
            .map(|o| OrgSummary {
                name: o.login.clone(),
                description: o.description.unwrap_or_default(),
                url: format!("https://github.com/{}", o.login),
            })
            .collect())
    }

    pub async fn get_all_repos(
        &self,
        org_filter: Option<&str>,
    ) -> Result<Vec<(String, Repository)>, String> {
        let orgs = self.resolve_orgs(org_filter).await?;
        let mut all = Vec::new();
        for org in &orgs {
            match self.list_org_repos(org).await {
                Ok(repos) => {
                    for repo in repos {
                        all.push((org.clone(), repo));
                    }
                }
                Err(e) => {
                    tracing::warn!("Failed to list repos for org {org}: {e}");
                }
            }
        }
        Ok(all)
    }

    pub async fn get_repo_summaries(
        &self,
        org_filter: Option<&str>,
        sort: Option<&str>,
    ) -> Result<Vec<RepoSummary>, String> {
        let repos = self.get_all_repos(org_filter).await?;
        let now = Utc::now();
        let mut summaries: Vec<RepoSummary> = repos
            .into_iter()
            .map(|(org, r)| {
                let (last_push, days) = format_push_date(r.pushed_at, now);
                let status = if r.archived {
                    "archived"
                } else if days > 365 {
                    "stale"
                } else {
                    "active"
                };
                RepoSummary {
                    org,
                    name: r.name,
                    language: r.language.unwrap_or_else(|| "-".into()),
                    stars: r.stargazers_count,
                    forks: r.forks_count,
                    open_issues: r.open_issues_count,
                    last_push,
                    days_since_push: days,
                    status: status.to_string(),
                    url: r.html_url,
                }
            })
            .collect();

        match sort.unwrap_or("activity") {
            "stars" => summaries.sort_by(|a, b| b.stars.cmp(&a.stars)),
            "name" => summaries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            "staleness" => summaries.sort_by(|a, b| b.days_since_push.cmp(&a.days_since_push)),
            _ => summaries.sort_by(|a, b| a.days_since_push.cmp(&b.days_since_push)), // activity
        }

        Ok(summaries)
    }

    pub async fn find_stale_repos(
        &self,
        days_threshold: i64,
        org_filter: Option<&str>,
    ) -> Result<Vec<StaleRepo>, String> {
        let repos = self.get_all_repos(org_filter).await?;
        let now = Utc::now();
        let mut stale: Vec<StaleRepo> = repos
            .into_iter()
            .filter_map(|(org, r)| {
                if r.archived {
                    return None;
                }
                let (last_push, days) = format_push_date(r.pushed_at, now);
                if days >= days_threshold {
                    Some(StaleRepo {
                        org,
                        name: r.name,
                        last_push,
                        days_stale: days,
                        stars: r.stargazers_count,
                        language: r.language.unwrap_or_else(|| "-".into()),
                        url: r.html_url,
                    })
                } else {
                    None
                }
            })
            .collect();

        stale.sort_by(|a, b| b.days_stale.cmp(&a.days_stale));
        Ok(stale)
    }

    pub async fn get_all_issues(
        &self,
        org_filter: Option<&str>,
    ) -> Result<Vec<IssueSummary>, String> {
        let repos = self.get_all_repos(org_filter).await?;
        let mut all_issues = Vec::new();

        for (org, repo) in &repos {
            if repo.archived || repo.open_issues_count == 0 {
                continue;
            }
            match self.list_repo_issues(org, &repo.name).await {
                Ok(issues) => {
                    for issue in issues {
                        // Skip pull requests (GitHub includes them in issues endpoint)
                        if issue.pull_request.is_some() {
                            continue;
                        }
                        all_issues.push(IssueSummary {
                            org: org.clone(),
                            repo: repo.name.clone(),
                            number: issue.number,
                            title: issue.title,
                            author: issue
                                .user
                                .map(|u| u.login)
                                .unwrap_or_else(|| "unknown".into()),
                            labels: if issue.labels.is_empty() {
                                "-".into()
                            } else {
                                issue
                                    .labels
                                    .iter()
                                    .map(|l| l.name.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            },
                            updated: issue.updated_at.format("%Y-%m-%d").to_string(),
                            url: issue.html_url,
                        });
                    }
                }
                Err(e) => {
                    tracing::warn!("Failed to list issues for {org}/{}: {e}", repo.name);
                }
            }
        }

        all_issues.sort_by(|a, b| b.updated.cmp(&a.updated));
        Ok(all_issues)
    }

    pub async fn get_stats(&self, org_filter: Option<&str>) -> Result<OrgStats, String> {
        let repos = self.get_all_repos(org_filter).await?;
        let mut total_stars = 0u32;
        let mut total_forks = 0u32;
        let mut total_open_issues = 0u32;
        let mut lang_map = std::collections::HashMap::new();
        let mut most_starred: Option<RepoRef> = None;
        let mut most_forked: Option<RepoRef> = None;

        for (org, r) in &repos {
            total_stars += r.stargazers_count;
            total_forks += r.forks_count;
            total_open_issues += r.open_issues_count;

            if let Some(lang) = &r.language {
                *lang_map.entry(lang.clone()).or_insert(0usize) += 1;
            }

            if r.stargazers_count > 0 {
                if most_starred
                    .as_ref()
                    .map_or(true, |m| r.stargazers_count > m.count)
                {
                    most_starred = Some(RepoRef {
                        org: org.clone(),
                        name: r.name.clone(),
                        count: r.stargazers_count,
                    });
                }
            }
            if r.forks_count > 0 {
                if most_forked
                    .as_ref()
                    .map_or(true, |m| r.forks_count > m.count)
                {
                    most_forked = Some(RepoRef {
                        org: org.clone(),
                        name: r.name.clone(),
                        count: r.forks_count,
                    });
                }
            }
        }

        let mut languages: Vec<LanguageCount> = lang_map
            .into_iter()
            .map(|(language, count)| LanguageCount { language, count })
            .collect();
        languages.sort_by(|a, b| b.count.cmp(&a.count));

        Ok(OrgStats {
            total_repos: repos.len(),
            total_stars,
            total_forks,
            total_open_issues,
            languages,
            most_starred,
            most_forked,
        })
    }

    pub async fn get_overview(
        &self,
        org_filter: Option<&str>,
        days_threshold: i64,
    ) -> Result<OverviewData, String> {
        let repos = self.get_all_repos(org_filter).await?;
        let now = Utc::now();

        let mut total_stars = 0u32;
        let mut total_forks = 0u32;
        let mut total_open_issues = 0u32;
        let mut lang_map = std::collections::HashMap::new();
        let mut active = Vec::new();
        let mut stale = Vec::new();

        for (org, r) in &repos {
            total_stars += r.stargazers_count;
            total_forks += r.forks_count;
            total_open_issues += r.open_issues_count;

            if let Some(lang) = &r.language {
                *lang_map.entry(lang.clone()).or_insert(0usize) += 1;
            }

            if !r.archived {
                let (last_push, days) = format_push_date(r.pushed_at, now);
                let summary = RepoSummary {
                    org: org.clone(),
                    name: r.name.clone(),
                    language: r.language.clone().unwrap_or_else(|| "-".into()),
                    stars: r.stargazers_count,
                    forks: r.forks_count,
                    open_issues: r.open_issues_count,
                    last_push: last_push.clone(),
                    days_since_push: days,
                    status: if days >= days_threshold {
                        "stale".into()
                    } else {
                        "active".into()
                    },
                    url: r.html_url.clone(),
                };
                if days >= days_threshold {
                    stale.push(StaleRepo {
                        org: org.clone(),
                        name: r.name.clone(),
                        last_push,
                        days_stale: days,
                        stars: r.stargazers_count,
                        language: r.language.clone().unwrap_or_else(|| "-".into()),
                        url: r.html_url.clone(),
                    });
                } else {
                    active.push(summary);
                }
            }
        }

        active.sort_by(|a, b| a.days_since_push.cmp(&b.days_since_push));
        active.truncate(10);
        stale.sort_by(|a, b| b.days_stale.cmp(&a.days_stale));
        stale.truncate(10);

        let mut languages: Vec<LanguageCount> = lang_map
            .into_iter()
            .map(|(language, count)| LanguageCount { language, count })
            .collect();
        languages.sort_by(|a, b| b.count.cmp(&a.count));
        languages.truncate(5);

        // Fetch recent issues (up to 3 per repo, top 10 total)
        let mut recent_issues = Vec::new();
        for (org, repo) in &repos {
            if repo.archived || repo.open_issues_count == 0 {
                continue;
            }
            if let Ok(issues) = self.list_repo_issues(org, &repo.name).await {
                let mut count = 0;
                for issue in issues {
                    if issue.pull_request.is_some() {
                        continue;
                    }
                    recent_issues.push(IssueSummary {
                        org: org.clone(),
                        repo: repo.name.clone(),
                        number: issue.number,
                        title: issue.title,
                        author: issue
                            .user
                            .map(|u| u.login)
                            .unwrap_or_else(|| "unknown".into()),
                        labels: if issue.labels.is_empty() {
                            "-".into()
                        } else {
                            issue
                                .labels
                                .iter()
                                .map(|l| l.name.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        },
                        updated: issue.updated_at.format("%Y-%m-%d").to_string(),
                        url: issue.html_url,
                    });
                    count += 1;
                    if count >= 3 {
                        break;
                    }
                }
            }
        }
        recent_issues.sort_by(|a, b| b.updated.cmp(&a.updated));
        recent_issues.truncate(10);

        Ok(OverviewData {
            total_repos: repos.len(),
            total_stars,
            total_forks,
            total_open_issues,
            top_languages: languages,
            recently_active: active,
            stale_repos: stale,
            recent_issues,
        })
    }
}

fn format_push_date(pushed_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> (String, i64) {
    match pushed_at {
        Some(dt) => {
            let days = (now - dt).num_days();
            (dt.format("%Y-%m-%d").to_string(), days)
        }
        None => ("never".to_string(), i64::MAX),
    }
}
