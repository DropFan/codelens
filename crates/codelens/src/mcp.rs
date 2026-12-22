//! MCP server: expose codelens analysis to AI agents over stdio.
//!
//! `codelens mcp` speaks the Model Context Protocol so coding agents
//! (Claude Code, Cursor, ...) can query repository statistics, health
//! scores, hotspots, and change coupling before editing code. Tools
//! return compact JSON strings mirroring the shape of the `-f json` CLI
//! output.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use anyhow::Context;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{ServerCapabilities, ServerConfig};
use rmcp::{tool, tool_handler, tool_router, ServerHandler};

use codelens_core::insight::health;
use codelens_core::insight::scoring::HealthModelVersion;
use codelens_core::Config;

mod cache;
mod request;

use cache::AnalysisCache;
use request::{
    arg_path, coupling_query_from_mcp, health_top_n, hotspot_query_from_mcp, CouplingArgs,
    FileArgs, GitWindowArgs, HotspotArgs, PathArgs,
};

/// Analysis defaults matching the CLI (smart excludes, gitignore, all cores).
fn default_config() -> Config {
    let mut config = Config::default();
    config.walker.threads = num_cpus::get();
    config.filter.smart_exclude = true;
    config
}

/// Run blocking analysis work off the async runtime; errors come back as
/// a JSON error object so agents always get parseable output.
async fn run_blocking<F>(f: F) -> String
where
    F: FnOnce() -> anyhow::Result<String> + Send + 'static,
{
    let outcome = tokio::task::spawn_blocking(f).await;
    match outcome {
        Ok(Ok(json)) => json,
        Ok(Err(e)) => serde_json::json!({ "error": e.to_string() }).to_string(),
        Err(e) => serde_json::json!({ "error": format!("task panicked: {e}") }).to_string(),
    }
}

#[derive(Clone)]
pub struct CodelensServer {
    config: Config,
    cache: Arc<Mutex<AnalysisCache>>,
}

impl Default for CodelensServer {
    fn default() -> Self {
        Self::new()
    }
}

fn health_report(
    result: &codelens_core::AnalysisResult,
    top_n: usize,
    version: HealthModelVersion,
) -> codelens_core::insight::health::HealthReport {
    let model = crate::commands::scoring_model_for(version, result.summary.dup_scanned);
    health::score(result, model.as_ref(), top_n)
}

#[tool_router]
impl CodelensServer {
    pub fn new() -> Self {
        Self {
            config: default_config(),
            cache: Arc::new(Mutex::new(AnalysisCache::default())),
        }
    }

    pub fn with_config(config: Config) -> Self {
        Self {
            config,
            cache: Arc::new(Mutex::new(AnalysisCache::default())),
        }
    }

    #[tool(
        description = "Repository overview: files, lines, languages, complexity, test file and line counts, and estimated LLM token count. Use before working in an unfamiliar repository."
    )]
    async fn repo_overview(&self, Parameters(args): Parameters<PathArgs>) -> String {
        let config = self.config.clone();
        let cache = Arc::clone(&self.cache);
        run_blocking(move || {
            let path = arg_path(args.path);
            let result = cache
                .lock()
                .map_err(|_| anyhow::anyhow!("analysis cache lock was poisoned"))?
                .analysis(&path, &config)?;
            Ok(serde_json::to_string(&result.summary)?)
        })
        .await
    }

    #[tool(
        description = "Current code health (A-F grades): project score, per-dimension scores, worst directories and files. Accepts path and top. The legacy since parameter is ignored. Empty or incomplete scans return a JSON error."
    )]
    async fn code_health(&self, Parameters(args): Parameters<GitWindowArgs>) -> String {
        let config = self.config.clone();
        let cache = Arc::clone(&self.cache);
        run_blocking(move || {
            let top_n = health_top_n(&args, &config);
            let GitWindowArgs {
                path,
                since: _,
                top: _,
            } = args;
            let path = arg_path(path);
            let result = cache
                .lock()
                .map_err(|_| anyhow::anyhow!("analysis cache lock was poisoned"))?
                .analysis(&path, &config)?;
            crate::commands::compare::validate_analysis(&path.to_string_lossy(), &result)?;
            let report = health_report(&result, top_n, config.health_model);
            Ok(serde_json::to_string(&report)?)
        })
        .await
    }

    #[tool(
        description = "Change hotspots: files that are both complex and frequently changed (the likeliest bug sources), with code age and author concentration (knowledge islands: risky files effectively one person knows). Requires a git repository. The path limits results to the current filtered scan tree. Supports since, top, and functions; functions adds an approximate function-level breakdown using batched Git history reads. Use to gauge risk before touching a file."
    )]
    async fn hotspots(&self, Parameters(args): Parameters<HotspotArgs>) -> String {
        let config = self.config.clone();
        let cache = Arc::clone(&self.cache);
        run_blocking(move || {
            let path = arg_path(args.path.clone());
            let query = hotspot_query_from_mcp(&args, &config);
            let result = cache
                .lock()
                .map_err(|_| anyhow::anyhow!("analysis cache lock was poisoned"))?
                .analysis(&path, &config)?;
            let git_client =
                codelens_core::GitClient::detect(&path).context("Not a git repository")?;
            let since = codelens_core::git::parse_since(&query.since);
            let commits = git_client.commit_log(&since)?;
            let first_commits = git_client
                .first_commit_times()
                .context("Failed to read file age history")?;
            let now_ts = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .context("System clock is before the Unix epoch")?
                .as_secs() as i64;
            let run = crate::commands::hotspot::analyze_hotspots_from_history(
                &result,
                &git_client,
                &commits,
                &query,
                Some(&first_commits),
                Some(now_ts),
                &config,
            )?;
            Ok(serde_json::to_string(&run.report)?)
        })
        .await
    }

    #[tool(
        description = "Change coupling: file pairs that keep changing in the same commits (hidden dependencies). Requires a git repository. The path limits eligible files to the current filtered scan tree; deleted and out-of-scope files are excluded. Tests are excluded by default, include_tests restores them, and focusing a test file includes tests automatically. Supports since, top, focus, min_shared, min_coupling, and max_changeset. Use to learn what else usually changes when a given area changes."
    )]
    async fn change_coupling(&self, Parameters(args): Parameters<CouplingArgs>) -> String {
        let config = self.config.clone();
        let cache = Arc::clone(&self.cache);
        run_blocking(move || {
            let path = arg_path(args.path.clone());
            let query = coupling_query_from_mcp(&args, &config);
            let result = cache
                .lock()
                .map_err(|_| anyhow::anyhow!("analysis cache lock was poisoned"))?
                .analysis(&path, &config)?;
            let git_client =
                codelens_core::GitClient::detect(&path).context("Not a git repository")?;
            let since = codelens_core::git::parse_since(&query.since);
            let commits = git_client.commit_log(&since)?;
            let run = crate::commands::coupling::analyze_coupling_from_history(
                &result,
                &git_client,
                &commits,
                &query,
            );
            Ok(serde_json::to_string(&run.report)?)
        })
        .await
    }

    #[tool(
        description = "Metrics for one source file: lines, size, cyclomatic/cognitive complexity, nesting depth, and its health score with the weakest dimension."
    )]
    async fn file_metrics(&self, Parameters(args): Parameters<FileArgs>) -> String {
        let config = self.config.clone();
        let cache = Arc::clone(&self.cache);
        run_blocking(move || {
            let path = PathBuf::from(&args.file);
            anyhow::ensure!(path.is_file(), "expected a source file: {}", args.file);
            let result = cache
                .lock()
                .map_err(|_| anyhow::anyhow!("analysis cache lock was poisoned"))?
                .analysis(&path, &config)?;
            let [stats] = result.files.as_slice() else {
                anyhow::bail!("file not recognized as source code: {}", args.file);
            };
            let report = health_report(&result, 1, config.health_model);
            Ok(serde_json::json!({
                "stats": stats,
                "health": report.worst_files.first(),
            })
            .to_string())
        })
        .await
    }
}

#[tool_handler]
impl ServerHandler for CodelensServer {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::default();
        info.capabilities = ServerCapabilities::builder().enable_tools().build();
        info.instructions = Some(
            "codelens analyzes a code repository: statistics (repo_overview), \
             health grades (code_health), git change hotspots (hotspots), \
             change coupling (change_coupling), and per-file metrics \
             (file_metrics). Paths are directories unless noted. By default, \
             scans respect .gitignore, smart excludes and Linguist attributes. \
             Start with --no-min-gen to also skip files by generated markers or long lines."
                .to_string(),
        );
        info
    }
}

/// Run the MCP server over stdio until the client disconnects.
pub fn run(config: Config) -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        use rmcp::ServiceExt;
        let service = CodelensServer::with_config(config)
            .serve(rmcp::transport::stdio())
            .await?;
        service.waiting().await?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use codelens_core::{AnalysisResult, Summary};
    use std::time::Duration;

    fn empty_result(dup_scanned: bool) -> AnalysisResult {
        let summary = Summary {
            dup_scanned,
            ..Summary::default()
        };
        AnalysisResult {
            files: Vec::new(),
            summary,
            elapsed: Duration::ZERO,
            scanned_files: 0,
            skipped_files: 0,
            error_files: 0,
        }
    }

    #[test]
    fn health_report_uses_actual_duplication_scope() {
        assert_eq!(
            health_report(&empty_result(true), 10, HealthModelVersion::V2).model,
            "default-v2"
        );
        assert_eq!(
            health_report(&empty_result(false), 10, HealthModelVersion::V2).model,
            "default-v2-no-dup"
        );
        assert_eq!(
            health_report(&empty_result(true), 10, HealthModelVersion::V1).model,
            "default"
        );
    }

    fn empty_coupling_args() -> CouplingArgs {
        CouplingArgs {
            path: None,
            since: None,
            top: None,
            focus: None,
            min_shared: None,
            min_coupling: None,
            max_changeset: None,
            include_tests: None,
        }
    }

    fn empty_hotspot_args() -> HotspotArgs {
        HotspotArgs {
            path: None,
            since: None,
            top: None,
            functions: false,
        }
    }

    fn empty_health_args() -> GitWindowArgs {
        GitWindowArgs {
            path: None,
            since: None,
            top: None,
        }
    }

    #[test]
    fn health_arguments_override_server_config_then_defaults() {
        let mut config = Config::default();
        config.output.top_n = Some(7);
        assert_eq!(health_top_n(&empty_health_args(), &config), 7);

        let args = GitWindowArgs {
            top: Some(3),
            ..empty_health_args()
        };
        assert_eq!(health_top_n(&args, &config), 3);

        config.output.top_n = None;
        assert_eq!(health_top_n(&empty_health_args(), &config), 10);
    }

    #[test]
    fn hotspot_arguments_override_server_config_then_defaults() {
        let mut config = Config::default();
        config.output.top_n = Some(7);
        let configured = hotspot_query_from_mcp(&empty_hotspot_args(), &config);
        assert_eq!(configured.top_n, 7);
        assert_eq!(configured.since, "90d");
        assert!(!configured.functions);

        let args = HotspotArgs {
            since: Some("30d".to_string()),
            top: Some(3),
            functions: true,
            ..empty_hotspot_args()
        };
        let overridden = hotspot_query_from_mcp(&args, &config);
        assert_eq!(overridden.top_n, 3);
        assert_eq!(overridden.since, "30d");
        assert!(overridden.functions);

        config.output.top_n = None;
        assert_eq!(
            hotspot_query_from_mcp(&empty_hotspot_args(), &config).top_n,
            crate::commands::hotspot::DEFAULT_HOTSPOT_TOP
        );
    }

    #[test]
    fn coupling_arguments_override_server_config_then_defaults() {
        let mut config = Config::default();
        config.output.top_n = Some(7);
        assert_eq!(
            coupling_query_from_mcp(&empty_coupling_args(), &config).top_n,
            7
        );

        let args = CouplingArgs {
            top: Some(3),
            min_shared: Some(2),
            min_coupling: Some(40.0),
            max_changeset: Some(12),
            include_tests: Some(true),
            ..empty_coupling_args()
        };
        let query = coupling_query_from_mcp(&args, &config);
        assert_eq!(query.top_n, 3);
        assert_eq!(query.min_shared, 2);
        assert_eq!(query.min_coupling, 40.0);
        assert_eq!(query.max_changeset, 12);
        assert!(query.include_tests);

        config.output.top_n = None;
        assert_eq!(
            coupling_query_from_mcp(&empty_coupling_args(), &config).top_n,
            20
        );
    }

    #[test]
    fn cli_and_mcp_coupling_return_the_same_report() {
        let repo = crate::commands::coupling::tests::coupling_fixture();
        let path = repo.path().join("src");
        let focus = "src/a_test.rs";

        let cli = crate::cli::Cli::try_parse_from([
            "codelens",
            "coupling",
            path.to_str().unwrap(),
            "--since",
            "2000-01-01",
            "--for",
            focus,
            "--min-shared",
            "1",
            "--min-coupling",
            "0",
            "--max-changeset",
            "30",
            "--top",
            "1",
        ])
        .unwrap();
        let crate::cli::Command::Coupling(cli_args) = cli.command.unwrap() else {
            panic!("expected coupling command");
        };
        let mut cli_config = crate::commands::coupling::tests::fixture_config();
        cli_config.output.top_n = Some(1);
        let cli_query = crate::commands::coupling::query_from_cli(&cli_args, &cli_config);
        let cli_report =
            crate::commands::coupling::analyze_coupling(&cli_args.paths, &cli_config, &cli_query)
                .unwrap()
                .report;

        let mut mcp_config = crate::commands::coupling::tests::fixture_config();
        mcp_config.output.top_n = Some(9);
        let mcp_args = CouplingArgs {
            path: Some(path.to_string_lossy().into_owned()),
            since: Some("2000-01-01".to_string()),
            top: Some(1),
            focus: Some(focus.to_string()),
            min_shared: Some(1),
            min_coupling: Some(0.0),
            max_changeset: Some(30),
            include_tests: Some(false),
        };
        let mcp_query = coupling_query_from_mcp(&mcp_args, &mcp_config);
        let mcp_report = crate::commands::coupling::analyze_coupling(
            &[arg_path(mcp_args.path)],
            &mcp_config,
            &mcp_query,
        )
        .unwrap()
        .report;

        assert_eq!(
            serde_json::to_value(cli_report).unwrap(),
            serde_json::to_value(mcp_report).unwrap()
        );
    }

    #[test]
    fn health_report_scores_empty_analysis_as_f() {
        let report = health_report(&empty_result(false), 10, HealthModelVersion::V2);
        assert_eq!(report.score, 0.0);
        assert_eq!(report.grade.to_string(), "F");
        assert_eq!(report.assessment.to_string(), "insufficient-data");
        assert!(report.dimensions.is_empty());
    }

    #[tokio::test]
    async fn code_health_rejects_empty_scans_in_both_models() {
        let dir = tempfile::tempdir().unwrap();
        for version in [HealthModelVersion::V1, HealthModelVersion::V2] {
            let mut config = default_config();
            config.health_model = version;
            let server = CodelensServer::with_config(config);
            let response = server
                .code_health(Parameters(GitWindowArgs {
                    path: Some(dir.path().display().to_string()),
                    ..empty_health_args()
                }))
                .await;
            let value: serde_json::Value = serde_json::from_str(&response).unwrap();
            assert!(value["error"].as_str().unwrap().contains("no files"));
            assert!(value.get("score").is_none());
        }
    }

    #[test]
    fn analysis_cache_reuses_stable_trees_and_invalidates_workspace_changes() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("src/lib.rs");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "pub fn first() {}\n").unwrap();
        let empty = dir.path().join("empty");
        std::fs::create_dir(&empty).unwrap();

        let config = default_config();
        let mut cache = AnalysisCache::default();
        let first = cache.analysis(dir.path(), &config).unwrap();
        let reused = cache.analysis(dir.path(), &config).unwrap();
        assert!(std::sync::Arc::ptr_eq(&first, &reused));

        std::fs::write(&source, "pub fn first() {}\npub fn second() {}\n").unwrap();
        let changed = cache.analysis(dir.path(), &config).unwrap();
        assert!(!std::sync::Arc::ptr_eq(&first, &changed));
        assert_eq!(changed.summary.complexity.functions, 2);

        std::fs::write(empty.join("new.rs"), "pub fn added() {}\n").unwrap();
        let added = cache.analysis(dir.path(), &config).unwrap();
        assert!(!std::sync::Arc::ptr_eq(&changed, &added));
        assert_eq!(added.summary.total_files, 2);
    }

    #[test]
    fn analysis_cache_reuses_repeated_file_scans() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("src/lib.rs");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "pub fn cached() {}\n").unwrap();

        let config = default_config();
        let mut cache = AnalysisCache::default();
        let first = cache.analysis(&source, &config).unwrap();
        let reused = cache.analysis(&source, &config).unwrap();

        assert_eq!(cache.len(), 1);
        assert!(std::sync::Arc::ptr_eq(&first, &reused));
        assert_eq!(reused.summary.total_files, 1);
    }

    #[tokio::test]
    async fn file_metrics_requires_a_single_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("main.rs");
        std::fs::write(&file, "fn main() {}\n").unwrap();
        let server = CodelensServer::new();
        let query = |path: &std::path::Path| {
            server.file_metrics(Parameters(FileArgs {
                file: path.display().to_string(),
            }))
        };
        let invalid: serde_json::Value = serde_json::from_str(&query(dir.path()).await).unwrap();
        assert!(invalid["error"].as_str().unwrap().contains("file"));
        let valid: serde_json::Value = serde_json::from_str(&query(&file).await).unwrap();
        assert!(valid["stats"]["path"].is_string());
        assert_eq!(valid["stats"]["path"], valid["health"]["path"]);
    }
}
