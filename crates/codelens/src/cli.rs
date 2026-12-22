//! CLI argument definitions.

use std::path::PathBuf;

use clap::builder::styling::{AnsiColor, Effects, Styles};
use clap::error::ErrorKind;
use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};

const STYLES: Styles = Styles::styled()
    .header(AnsiColor::Green.on_default().effects(Effects::BOLD))
    .usage(AnsiColor::Green.on_default().effects(Effects::BOLD))
    .literal(AnsiColor::Cyan.on_default().effects(Effects::BOLD))
    .placeholder(AnsiColor::Cyan.on_default());

/// High performance code analysis tool.
#[derive(Parser, Debug)]
#[command(
    name = "codelens",
    version,
    about = "High performance code analysis tool — stats, health scores, hotspots, change coupling, diffs, trends, cost estimation, and CI/AI quality gates\n\n\
        Author: Tiger <DropFan@Gmail.com>\n\
        GitHub: https://github.com/DropFan/codelens",
    styles = STYLES,
    after_help = EXAMPLES,
    override_usage = "codelens [OPTIONS] [PATHS]...\n       codelens [OPTIONS] <COMMAND>",
    subcommand_precedence_over_arg = true,
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,

    /// Files or directories to analyze (defaults to current directory).
    pub paths: Vec<PathBuf>,

    #[command(flatten)]
    pub filter: FilterArgs,

    #[command(flatten)]
    pub output: OutputArgs,

    #[command(flatten)]
    pub advanced: AdvancedArgs,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Analyze code health score.
    #[command(long_about = "Score code health across complexity, function size, \
        comment ratio, file size, nesting depth, and line duplication (skipped with \
        --no-dup-scan). V1 is the compatibility default; v2 scores files first, separates \
        supported inline tests, and marks results below 60% measurement coverage as \
        insufficient data. Reports at project, language, directory, and file levels. \
        Use --top to limit the reported directories and files.")]
    Health(HealthArgs),
    /// Detect change hotspots (churn x complexity).
    #[command(
        long_about = "Find the riskiest files in your codebase by combining git change \
        frequency (churn) with code complexity. Files that change often AND are complex are \
        the most likely sources of bugs. Requires a git repository."
    )]
    Hotspot(HotspotArgs),
    /// Find files that keep changing together (change coupling).
    #[command(
        long_about = "Mine git history for file pairs that repeatedly change in the same \
        commit. Strong coupling between files that the module structure does not connect \
        reveals hidden dependencies and refactoring targets. Requires a git repository.\n\n\
        Noise controls: --min-shared (minimum shared commits), --min-coupling (minimum \
        coupling percentage), --max-changeset (bulk commits above this size are ignored). \
        Test files are excluded by default; --include-tests restores them."
    )]
    Coupling(CouplingArgs),
    /// Compare two git refs: health delta, complexity delta, regressions.
    #[command(
        long_about = "Analyze two git refs (or a ref against the working tree) and report \
        what git diff cannot: health score movement, per-file grade regressions, and \
        complexity deltas. Line counts are shown as context only.\n\n\
        Examples:\n\
        codelens diff main              # main vs working tree\n\
        codelens diff main..HEAD        # two refs\n\
        codelens diff v1.0 v2.0 --fail-on-regression"
    )]
    Diff(DiffArgs),
    /// Track codebase trends with snapshots.
    #[command(
        long_about = "Save snapshots of codebase metrics and compare them over time. \
        Snapshots are stored in .codelens/snapshots/ as JSON files. References: \"latest\", \
        \"latest~N\" (Nth before latest), or date prefix like \"2025-01-01\". Filter and \
        scan options apply only to --save; --format and --output-file apply only to comparisons."
    )]
    Trend(TrendArgs),
    /// Run as an MCP server over stdio (for AI coding agents).
    #[cfg(feature = "mcp")]
    #[command(long_about = "Run an MCP server over stdio for AI coding agents.\n\n\
        Tools:\n\
        - repo_overview: repository statistics and estimated tokens\n\
        - code_health: health scores for the current scan\n\
        - hotspots: frequently changed, complex files and optional function details\n\
        - change_coupling: files that often change together\n\
        - file_metrics: metrics and health for one source file\n\n\
        Set filters, custom languages and the health model at server startup.\n\
        Example:\n\
        claude mcp add codelens -- codelens mcp")]
    Mcp(McpArgs),
    /// Estimate development cost using pluggable models.
    #[command(
        long_about = "Estimate development cost, schedule, and team size. Built-in models:\n\
        - cocomo-basic:  COCOMO I Basic (Boehm 1981)\n\
        - cocomo2:       COCOMO II Post-Architecture (Boehm 2000)\n\
        - putnam:        Putnam/SLIM Rayleigh curve model\n\
        - locomo:        LOCOMO LLM Output Cost Model\n\
        - all:           Run all models and show comparison table (default)\n\n\
        All parameters are configurable. Single model shows per-language breakdown."
    )]
    Estimate(EstimateArgs),
}

#[derive(Args, Debug)]
pub struct HealthArgs {
    /// Files or directories to analyze (defaults to current directory).
    #[arg(default_value = ".")]
    pub paths: Vec<PathBuf>,

    /// Exit non-zero if the project health is below this grade (A/B/C/D)
    /// or numeric score (0-100). V2 insufficient-data estimates also fail.
    #[arg(long, value_name = "GRADE|SCORE")]
    pub fail_under: Option<String>,

    /// Compare against a baseline: a snapshot reference ("latest",
    /// "latest~1", a date prefix) or a git ref ("main", "HEAD~1", a tag).
    #[arg(long, value_name = "REF")]
    pub baseline: Option<String>,

    /// Exit non-zero when health regressed against --baseline: the project
    /// or an existing file dropped a grade or at least 5 points, or a new
    /// file received an F, or the comparison has insufficient v2 data.
    /// Only changes fail the gate, never pre-existing debt.
    #[arg(long, requires = "baseline")]
    pub fail_on_regression: bool,

    /// Write the same health report to an additional FORMAT=FILE target.
    /// Repeat the flag to create multiple formats from one analysis.
    #[arg(long, value_name = "FORMAT=FILE")]
    pub emit: Vec<OutputTargetArg>,

    #[command(flatten)]
    pub filter: FilterArgs,

    #[command(flatten)]
    pub output: InsightOutputArgs,

    /// Health scoring pipeline [default: v1].
    #[arg(long, value_enum, value_name = "VERSION")]
    pub health_model: Option<HealthModelArg>,
}

#[derive(Args, Debug)]
pub struct HotspotArgs {
    /// Files or directories to analyze (defaults to current directory).
    #[arg(default_value = ".")]
    pub paths: Vec<PathBuf>,

    /// Time window (e.g. 30d, 4w, 6m, 1y, or YYYY-MM-DD).
    #[arg(long, default_value = "90d")]
    pub since: String,

    /// Break the top hotspot files down to function level (approximate:
    /// diff hunks intersected with heuristic function spans). Processes
    /// at most 10 files and shows at most 5 functions per file.
    #[arg(long)]
    pub functions: bool,

    #[command(flatten)]
    pub filter: FilterArgs,

    #[command(flatten)]
    pub output: InsightOutputArgs,
}

#[derive(Args, Debug)]
pub struct CouplingArgs {
    /// Files or directories to analyze (defaults to current directory).
    #[arg(default_value = ".")]
    pub paths: Vec<PathBuf>,

    /// Time window (e.g. 30d, 4w, 6m, 1y, or YYYY-MM-DD).
    #[arg(long, default_value = "90d")]
    pub since: String,

    /// Only show files coupled to this file (repo-relative path).
    /// Pointing at a test file implies --include-tests.
    #[arg(long = "for", value_name = "FILE")]
    pub focus: Option<PathBuf>,

    /// Minimum shared commits for a pair to be reported.
    #[arg(long, default_value_t = 5)]
    pub min_shared: usize,

    /// Minimum coupling percentage for a pair to be reported.
    #[arg(long, default_value_t = 30.0, value_name = "PERCENT")]
    pub min_coupling: f64,

    /// Ignore commits touching more files than this (bulk changes).
    #[arg(long, default_value_t = 30, value_name = "FILES")]
    pub max_changeset: usize,

    /// Include test files (excluded by default: a test changing with the
    /// code it tests is expected behavior, not a hidden dependency).
    #[arg(long)]
    pub include_tests: bool,

    #[command(flatten)]
    pub filter: FilterArgs,

    #[command(flatten)]
    pub output: InsightOutputArgs,
}

#[derive(Args, Debug)]
pub struct DiffArgs {
    /// Base git ref, or "FROM..TO" combined form ("FROM...TO" compares
    /// from the merge base).
    pub from: String,

    /// Target git ref (defaults to the working tree).
    pub to: Option<String>,

    /// Exit non-zero when health regressed from FROM to TO, or when the
    /// comparison has insufficient v2 data.
    #[arg(long)]
    pub fail_on_regression: bool,

    #[command(flatten)]
    pub filter: FilterArgs,

    #[command(flatten)]
    pub output: BasicOutputArgs,

    /// Health scoring pipeline [default: v1].
    #[arg(long, value_enum, value_name = "VERSION")]
    pub health_model: Option<HealthModelArg>,
}

#[derive(Args, Debug)]
pub struct TrendArgs {
    /// Project root (defaults to current directory). --save may accept
    /// additional files or directories to include in the snapshot.
    #[arg(default_value = ".")]
    pub paths: Vec<PathBuf>,

    /// Save a new snapshot.
    #[arg(long, conflicts_with_all = ["compare", "list"])]
    pub save: bool,

    /// Label for the snapshot.
    #[arg(long, requires = "save")]
    pub label: Option<String>,

    /// Compare two snapshot references (e.g. "latest~1 latest", "2026-04-01 latest").
    #[arg(
        long,
        num_args = 2,
        value_names = ["FROM", "TO"],
        conflicts_with_all = ["save", "list"]
    )]
    pub compare: Option<Vec<String>>,

    /// List all snapshots.
    #[arg(long, conflicts_with_all = ["save", "compare"])]
    pub list: bool,

    #[command(flatten)]
    pub filter: FilterArgs,

    #[command(flatten)]
    pub output: TrendOutputArgs,
}

#[cfg(feature = "mcp")]
#[derive(Args, Debug)]
pub struct McpArgs {
    #[command(flatten)]
    pub filter: FilterArgs,

    /// Health scoring pipeline used by MCP health reports [default: v1].
    #[arg(long, value_enum, value_name = "VERSION")]
    pub health_model: Option<HealthModelArg>,
}

#[derive(Args, Debug)]
pub struct EstimateArgs {
    /// Files or directories to analyze (defaults to current directory).
    #[arg(default_value = ".")]
    pub paths: Vec<PathBuf>,

    /// Estimation model (default: all models comparison).
    #[arg(long, value_enum, default_value = "all")]
    pub model: ModelArg,

    // ── Shared cost params ──
    /// Average annual salary in USD.
    #[arg(long, default_value = "56286")]
    pub avg_wage: f64,
    /// Overhead multiplier.
    #[arg(long, default_value = "2.4")]
    pub overhead: f64,

    // ── COCOMO Basic params ──
    /// COCOMO project type (cocomo-basic/all only) [default: organic].
    #[arg(long, value_enum)]
    pub project_type: Option<ProjectTypeArg>,
    /// Effort Adjustment Factor (cocomo-basic/cocomo2/all only) [default: 1.0].
    #[arg(long)]
    pub eaf: Option<f64>,

    // ── COCOMO II params ──
    /// COCOMO II scale factor sum (cocomo2/all only) [default: 18.97].
    #[arg(long)]
    pub sf_sum: Option<f64>,

    // ── Putnam params ──
    /// Putnam productivity constant Ck (putnam/all only) [default: 8000].
    #[arg(long)]
    pub ck: Option<f64>,
    /// Putnam manpower buildup index D0 (putnam/all only) [default: 15].
    #[arg(long)]
    pub d0: Option<f64>,

    // ── LOCOMO params ──
    /// LOCOMO pricing preset (locomo/all only) [default: medium].
    #[arg(long, value_enum)]
    pub locomo_preset: Option<LocomoPresetArg>,
    /// LLM input price per 1M tokens (locomo/all only; overrides preset).
    #[arg(long)]
    pub llm_input_price: Option<f64>,
    /// LLM output price per 1M tokens (locomo/all only; overrides preset).
    #[arg(long)]
    pub llm_output_price: Option<f64>,
    /// LLM tokens per second (locomo/all only; overrides preset).
    #[arg(long)]
    pub llm_tps: Option<f64>,

    #[command(flatten)]
    pub filter: FilterArgs,
    #[command(flatten)]
    pub output: EstimateOutputArgs,
}

#[derive(ValueEnum, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModelArg {
    CocomoBasic,
    Cocomo2,
    Putnam,
    Locomo,
    /// Run all models and show comparison table.
    #[default]
    All,
}

#[derive(ValueEnum, Clone, Copy, Debug, Default)]
pub enum ProjectTypeArg {
    #[default]
    Organic,
    SemiDetached,
    Embedded,
}

/// LOCOMO pricing tiers (values match scc's --locomo-preset).
#[derive(ValueEnum, Clone, Copy, Debug, Default)]
pub enum LocomoPresetArg {
    /// Frontier models: $10/$30 per 1M tokens, 30 TPS.
    Large,
    /// Balanced models: $3/$15 per 1M tokens, 50 TPS.
    #[default]
    Medium,
    /// Fast/cheap models: $0.50/$2 per 1M tokens, 100 TPS.
    Small,
    /// Self-hosted models: free, 15 TPS.
    Local,
}

/// Filter options.
#[derive(Args, Clone, Debug, Default)]
pub struct FilterArgs {
    /// Only count specified languages (comma-separated).
    #[arg(short, long, value_delimiter = ',')]
    pub lang: Option<Vec<String>>,

    /// Exclude patterns (comma-separated globs).
    #[arg(long, value_delimiter = ',')]
    pub exclude: Option<Vec<String>>,

    /// Exclude files matching regex pattern.
    #[arg(long)]
    pub exclude_files: Option<String>,

    /// Include only files matching regex pattern.
    #[arg(long)]
    pub include_files: Option<String>,

    /// Minimum line count filter.
    #[arg(long)]
    pub min_lines: Option<usize>,

    /// Maximum line count filter.
    #[arg(long)]
    pub max_lines: Option<usize>,

    /// Maximum directory depth (0 = unlimited).
    #[arg(short, long)]
    pub depth: Option<usize>,

    /// Count extensions as another language, e.g. "jsp:html,tpl:php"
    /// (MATLAB repos: "m:matlab", since .m defaults to Objective-C).
    #[arg(long, value_name = "EXT:LANG,...")]
    pub count_as: Option<String>,

    /// Include dependency/build files and Linguist-vendored/generated code;
    /// ignore files and explicit filters still apply.
    #[arg(short, long)]
    pub all: bool,

    /// Disable .gitignore rules.
    #[arg(long)]
    pub no_gitignore: bool,

    /// Disable smart directory exclusion.
    #[arg(long)]
    pub no_smart_exclude: bool,

    /// Skip files whose content duplicates an already-counted file.
    #[arg(long)]
    pub no_duplicates: bool,

    /// Skip minified/generated files (long lines or generated markers).
    #[arg(long)]
    pub no_min_gen: bool,

    /// Ignore .gitattributes linguist attributes (linguist-language,
    /// linguist-vendored, linguist-generated are honored by default).
    #[arg(long)]
    pub no_linguist: bool,
}

/// Output options.
#[derive(Args, Clone, Debug, Default)]
pub struct OutputArgs {
    /// Output format [default: console].
    // Left as `Option` so config-file values are only overridden when the
    // user explicitly passes the flag.
    #[arg(short, long, value_enum)]
    pub format: Option<OutputFormatArg>,

    /// Output file path.
    #[arg(short = 'O', long)]
    pub output_file: Option<PathBuf>,

    /// Hide detailed statistics tables in human-readable output.
    #[arg(short, long)]
    pub summary: bool,

    /// Suppress report output on stdout; warnings and errors still use stderr.
    /// An explicit -O file is still written.
    #[arg(short, long)]
    pub quiet: bool,

    /// Statistics table sort order [default: lines].
    #[arg(long, value_enum)]
    pub sort: Option<SortByArg>,

    /// Limit health items and statistics tables to N results.
    #[arg(long)]
    pub top: Option<usize>,

    /// Show a per-file statistics table (respects --sort and --top).
    #[arg(long)]
    pub by_file: bool,

    /// Show a per-directory statistics tree (cumulative totals).
    #[arg(long)]
    pub by_dir: bool,

    /// Directory tree depth for --by-dir [default: 3].
    #[arg(long, value_name = "N")]
    pub dir_depth: Option<usize>,

    /// Show estimated LLM token counts and context-window fit.
    #[arg(long)]
    pub tokens: bool,
}

/// Output options shared by health, hotspot, and coupling reports.
#[derive(Args, Clone, Debug, Default)]
pub struct InsightOutputArgs {
    /// Output format [default: console].
    #[arg(short, long, value_enum)]
    pub format: Option<OutputFormatArg>,

    /// Output file path.
    #[arg(short = 'O', long)]
    pub output_file: Option<PathBuf>,

    /// Suppress report output on stdout; warnings and errors still use stderr.
    /// An explicit -O file is still written.
    #[arg(short, long)]
    pub quiet: bool,

    /// Limit reported directories/files or ranked results to N.
    #[arg(long)]
    pub top: Option<usize>,
}

/// Output options for reports that do not expose report-item limits.
#[derive(Args, Clone, Debug, Default)]
pub struct BasicOutputArgs {
    /// Output format [default: console].
    #[arg(short, long, value_enum)]
    pub format: Option<OutputFormatArg>,

    /// Output file path.
    #[arg(short = 'O', long)]
    pub output_file: Option<PathBuf>,

    /// Suppress report output on stdout; warnings and errors still use stderr.
    /// An explicit -O file is still written.
    #[arg(short, long)]
    pub quiet: bool,
}

/// Output options for trend comparisons. SARIF has no trend finding semantics.
#[derive(Args, Clone, Debug, Default)]
pub struct TrendOutputArgs {
    /// Output format [default: console].
    #[arg(
        short,
        long,
        value_enum,
        conflicts_with_all = ["save", "list"]
    )]
    pub format: Option<NonSarifOutputFormatArg>,

    /// Output file path (comparison mode only).
    #[arg(short = 'O', long, conflicts_with_all = ["save", "list"])]
    pub output_file: Option<PathBuf>,

    /// Suppress report output on stdout; warnings and errors still use stderr.
    /// An explicit -O file is still written.
    #[arg(short, long)]
    pub quiet: bool,
}

/// Output options for cost estimation. SARIF has no estimation finding semantics.
#[derive(Args, Clone, Debug, Default)]
pub struct EstimateOutputArgs {
    /// Output format [default: console].
    #[arg(short, long, value_enum)]
    pub format: Option<NonSarifOutputFormatArg>,

    /// Output file path.
    #[arg(short = 'O', long)]
    pub output_file: Option<PathBuf>,

    /// Hide per-language details in human-readable output (requires a single --model).
    #[arg(short, long)]
    pub summary: bool,

    /// Suppress report output on stdout; warnings and errors still use stderr.
    /// An explicit -O file is still written.
    #[arg(short, long)]
    pub quiet: bool,

    /// Show only top N languages (requires a single --model).
    #[arg(long)]
    pub top: Option<usize>,
}

/// Advanced options.
///
/// Most of these are `global` so they also work after a subcommand,
/// e.g. `codelens health . -j 4 --config my.toml`.
#[derive(Args, Debug)]
pub struct AdvancedArgs {
    /// Number of threads (defaults to CPU count).
    #[arg(short = 'j', long, global = true)]
    pub threads: Option<usize>,

    /// Skip line-level duplication analysis (ULOC is not collected and
    /// the Duplication dimension is omitted from the health score);
    /// saves memory on very large codebases. Unlike --no-duplicates,
    /// which skips files whose content duplicates an already-counted
    /// file, no files are excluded.
    #[arg(long, global = true)]
    pub no_dup_scan: bool,

    /// Health scoring pipeline used by the default report, health, diff,
    /// and MCP. V1 remains the default for compatibility; v2 scores files
    /// first, separates supported inline tests, and reports measurement
    /// confidence. Other subcommands are unaffected.
    #[arg(long, value_enum, value_name = "VERSION")]
    pub health_model: Option<HealthModelArg>,

    /// Configuration file path. By default, loads .codelens.toml from the
    /// current directory. CLI flags override config values, which override
    /// built-in defaults.
    #[arg(short, long, global = true)]
    pub config: Option<PathBuf>,

    /// Don't load .codelens.toml or an explicitly selected config file.
    #[arg(long, global = true)]
    pub no_config: bool,

    /// Load custom language definitions from a TOML file, added on top
    /// of the built-in languages; a definition with the same id replaces
    /// the built-in entirely (verify with --list-languages).
    #[arg(long, global = true, value_name = "PATH")]
    pub languages_file: Option<PathBuf>,

    /// List built-in and configured languages.
    #[arg(long)]
    pub list_languages: bool,
}

/// Output format argument.
#[derive(ValueEnum, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OutputFormatArg {
    #[default]
    Console,
    Json,
    Csv,
    Markdown,
    Html,
    /// Prometheus/OpenMetrics text format (for scraping).
    Openmetrics,
    /// shields.io endpoint badge JSON.
    Badge,
    /// SARIF 2.1.0 for GitHub code scanning / reviewdog.
    Sarif,
}

/// Output formats for reports that do not support SARIF.
#[derive(ValueEnum, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NonSarifOutputFormatArg {
    #[default]
    Console,
    Json,
    Csv,
    Markdown,
    Html,
    Openmetrics,
    Badge,
}

impl Cli {
    pub fn parse_validated() -> Self {
        Self::try_parse()
            .and_then(Self::validate)
            .unwrap_or_else(|error| error.exit())
    }

    #[cfg(test)]
    pub fn try_parse_validated_from<I, T>(args: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        Self::try_parse_from(args).and_then(Self::validate)
    }

    fn validate(mut self) -> Result<Self, clap::Error> {
        if self.advanced.list_languages {
            if self.command.is_some() {
                return Err(cli_argument_error(
                    "--list-languages cannot be combined with a subcommand",
                ));
            }
            if !self.paths.is_empty() {
                return Err(cli_argument_error(
                    "--list-languages does not accept analysis paths",
                ));
            }
            if let Some(option) = self
                .filter
                .first_specified()
                .or_else(|| self.output.first_specified())
            {
                return Err(cli_argument_error(format!(
                    "{option} is not used by --list-languages"
                )));
            }
            let unrelated = [
                (self.advanced.threads.is_some(), "--threads"),
                (self.advanced.no_dup_scan, "--no-dup-scan"),
                (self.advanced.health_model.is_some(), "--health-model"),
            ]
            .into_iter()
            .find_map(|(specified, name)| specified.then_some(name));
            if let Some(option) = unrelated {
                return Err(cli_argument_error(format!(
                    "{option} is not used by --list-languages"
                )));
            }
            return Ok(self);
        }

        if self.command.is_some() && !self.paths.is_empty() {
            return Err(cli_argument_error(
                "PATHS must follow the subcommand (for example, `codelens health src`)",
            ));
        }

        let root_filter = self.filter.clone();
        let root_output = self.output.clone();
        let root_health_model = self.advanced.health_model;
        let root_threads = self.advanced.threads;
        let root_no_dup_scan = self.advanced.no_dup_scan;
        let root_languages_file = self.advanced.languages_file.clone();
        let root_config = self.advanced.config.clone();
        let root_no_config = self.advanced.no_config;

        if let Some(command) = self.command.as_mut() {
            match command {
                Command::Health(args) => {
                    args.filter.inherit(&root_filter);
                    args.output.inherit(&root_output, false, true)?;
                    self.advanced.health_model = args.health_model.or(root_health_model);
                }
                Command::Hotspot(args) => {
                    reject_health_model(root_health_model, "hotspot")?;
                    args.filter.inherit(&root_filter);
                    args.output.inherit(&root_output, false, true)?;
                }
                Command::Coupling(args) => {
                    reject_health_model(root_health_model, "coupling")?;
                    args.filter.inherit(&root_filter);
                    args.output.inherit(&root_output, false, true)?;
                    validate_coupling_args(args)?;
                }
                Command::Diff(args) => {
                    args.filter.inherit(&root_filter);
                    args.output.inherit(&root_output)?;
                    self.advanced.health_model = args.health_model.or(root_health_model);
                }
                Command::Trend(args) => {
                    reject_health_model(root_health_model, "trend")?;
                    args.filter.inherit(&root_filter);
                    args.output.inherit(&root_output)?;
                    if !args.save && args.paths.len() > 1 {
                        return Err(cli_argument_error(
                            "trend list and comparison modes accept one project root; multiple analysis paths are only supported with trend --save",
                        ));
                    }
                    if (args.save || args.list)
                        && (args.output.format.is_some() || args.output.output_file.is_some())
                    {
                        return Err(cli_argument_error(
                            "--format and --output-file are only supported when trend compares snapshots",
                        ));
                    }
                    if !args.save {
                        if let Some(filter) = args.filter.first_specified() {
                            return Err(cli_argument_error(format!(
                                "{filter} is only supported with trend --save"
                            )));
                        }
                        let scan_option = [
                            (root_threads.is_some(), "--threads"),
                            (root_no_dup_scan, "--no-dup-scan"),
                            (root_languages_file.is_some(), "--languages-file"),
                        ]
                        .into_iter()
                        .find_map(|(specified, name)| specified.then_some(name));
                        if let Some(option) = scan_option {
                            return Err(cli_argument_error(format!(
                                "{option} is only supported with trend --save"
                            )));
                        }
                    }
                    if args.list && (root_config.is_some() || root_no_config) {
                        return Err(cli_argument_error(
                            "--config and --no-config are not used by trend --list",
                        ));
                    }
                }
                #[cfg(feature = "mcp")]
                Command::Mcp(args) => {
                    args.filter.inherit(&root_filter);
                    self.advanced.health_model = args.health_model.or(root_health_model);
                    if let Some(option) = root_output.first_specified() {
                        return Err(cli_argument_error(format!(
                            "{option} is not supported by the mcp command"
                        )));
                    }
                    reject_root_output(&root_output, false, false)?;
                }
                Command::Estimate(args) => {
                    reject_health_model(root_health_model, "estimate")?;
                    args.filter.inherit(&root_filter);
                    args.output.inherit(&root_output)?;
                    validate_estimate_numeric_args(args)?;
                    validate_estimate_model_args(args)?;
                    if args.model == ModelArg::All
                        && (args.output.summary || args.output.top.is_some())
                    {
                        return Err(cli_argument_error(
                            "--summary and --top require a single estimate --model",
                        ));
                    }
                }
            }
        }

        let effective_filter = match self.command.as_ref() {
            Some(Command::Health(args)) => &args.filter,
            Some(Command::Hotspot(args)) => &args.filter,
            Some(Command::Coupling(args)) => &args.filter,
            Some(Command::Diff(args)) => &args.filter,
            Some(Command::Trend(args)) => &args.filter,
            #[cfg(feature = "mcp")]
            Some(Command::Mcp(args)) => &args.filter,
            Some(Command::Estimate(args)) => &args.filter,
            None => &self.filter,
        };
        validate_filter_args(effective_filter)?;
        if self.command.is_none() {
            validate_default_output_args(&self.output)?;
        }

        Ok(self)
    }
}

fn reject_health_model(model: Option<HealthModelArg>, command: &str) -> Result<(), clap::Error> {
    if model.is_some() {
        return Err(cli_argument_error(format!(
            "--health-model is not supported by the {command} command"
        )));
    }
    Ok(())
}

fn cli_argument_error(message: impl Into<String>) -> clap::Error {
    Cli::command().error(ErrorKind::ArgumentConflict, message.into())
}

fn cli_value_error(message: impl Into<String>) -> clap::Error {
    Cli::command().error(ErrorKind::ValueValidation, message.into())
}

fn validate_filter_args(args: &FilterArgs) -> Result<(), clap::Error> {
    if let (Some(minimum), Some(maximum)) = (args.min_lines, args.max_lines) {
        if minimum > maximum {
            return Err(cli_value_error(format!(
                "--min-lines ({minimum}) cannot be greater than --max-lines ({maximum})"
            )));
        }
    }

    let Some(spec) = args.count_as.as_deref() else {
        return Ok(());
    };

    for mapping in spec.split(',') {
        let Some((extension, language)) = mapping.split_once(':') else {
            return Err(cli_value_error(format!(
                "invalid --count-as mapping '{mapping}': expected EXTENSION:LANGUAGE"
            )));
        };
        if extension.trim().is_empty() || language.trim().is_empty() {
            return Err(cli_value_error(format!(
                "invalid --count-as mapping '{mapping}': extension and language must not be empty"
            )));
        }
    }
    Ok(())
}

fn validate_default_output_args(args: &OutputArgs) -> Result<(), clap::Error> {
    if let Some(depth) = args.dir_depth {
        if depth == 0 {
            return Err(cli_value_error("--dir-depth must be greater than 0"));
        }
        if !args.by_dir {
            return Err(cli_argument_error("--dir-depth requires --by-dir"));
        }
    }
    Ok(())
}

fn validate_coupling_args(args: &CouplingArgs) -> Result<(), clap::Error> {
    if args.min_shared == 0 {
        return Err(cli_value_error("--min-shared must be greater than 0"));
    }
    if !args.min_coupling.is_finite() || !(0.0..=100.0).contains(&args.min_coupling) {
        return Err(cli_value_error(
            "--min-coupling must be a finite percentage between 0 and 100",
        ));
    }
    if args.max_changeset == 0 {
        return Err(cli_value_error("--max-changeset must be greater than 0"));
    }
    Ok(())
}

fn validate_estimate_numeric_args(args: &EstimateArgs) -> Result<(), clap::Error> {
    validate_non_negative("--avg-wage", args.avg_wage)?;
    validate_non_negative("--overhead", args.overhead)?;
    if let Some(value) = args.eaf {
        validate_positive("--eaf", value)?;
    }
    if let Some(value) = args.sf_sum {
        validate_non_negative("--sf-sum", value)?;
    }
    if let Some(value) = args.ck {
        validate_positive("--ck", value)?;
    }
    if let Some(value) = args.d0 {
        validate_positive("--d0", value)?;
    }
    if let Some(value) = args.llm_input_price {
        validate_non_negative("--llm-input-price", value)?;
    }
    if let Some(value) = args.llm_output_price {
        validate_non_negative("--llm-output-price", value)?;
    }
    if let Some(value) = args.llm_tps {
        validate_positive("--llm-tps", value)?;
    }
    Ok(())
}

fn validate_estimate_model_args(args: &EstimateArgs) -> Result<(), clap::Error> {
    let (model, unsupported) = match args.model {
        ModelArg::All => return Ok(()),
        ModelArg::CocomoBasic => (
            "cocomo-basic",
            [
                (args.sf_sum.is_some(), "--sf-sum"),
                (args.ck.is_some(), "--ck"),
                (args.d0.is_some(), "--d0"),
                (args.locomo_preset.is_some(), "--locomo-preset"),
                (args.llm_input_price.is_some(), "--llm-input-price"),
                (args.llm_output_price.is_some(), "--llm-output-price"),
                (args.llm_tps.is_some(), "--llm-tps"),
            ]
            .into_iter()
            .find_map(|(specified, name)| specified.then_some(name)),
        ),
        ModelArg::Cocomo2 => (
            "cocomo2",
            [
                (args.project_type.is_some(), "--project-type"),
                (args.ck.is_some(), "--ck"),
                (args.d0.is_some(), "--d0"),
                (args.locomo_preset.is_some(), "--locomo-preset"),
                (args.llm_input_price.is_some(), "--llm-input-price"),
                (args.llm_output_price.is_some(), "--llm-output-price"),
                (args.llm_tps.is_some(), "--llm-tps"),
            ]
            .into_iter()
            .find_map(|(specified, name)| specified.then_some(name)),
        ),
        ModelArg::Putnam => (
            "putnam",
            [
                (args.project_type.is_some(), "--project-type"),
                (args.eaf.is_some(), "--eaf"),
                (args.sf_sum.is_some(), "--sf-sum"),
                (args.locomo_preset.is_some(), "--locomo-preset"),
                (args.llm_input_price.is_some(), "--llm-input-price"),
                (args.llm_output_price.is_some(), "--llm-output-price"),
                (args.llm_tps.is_some(), "--llm-tps"),
            ]
            .into_iter()
            .find_map(|(specified, name)| specified.then_some(name)),
        ),
        ModelArg::Locomo => (
            "locomo",
            [
                (args.project_type.is_some(), "--project-type"),
                (args.eaf.is_some(), "--eaf"),
                (args.sf_sum.is_some(), "--sf-sum"),
                (args.ck.is_some(), "--ck"),
                (args.d0.is_some(), "--d0"),
            ]
            .into_iter()
            .find_map(|(specified, name)| specified.then_some(name)),
        ),
    };

    if let Some(option) = unsupported {
        return Err(cli_argument_error(format!(
            "{option} is not used by estimate --model {model}"
        )));
    }
    Ok(())
}

fn validate_non_negative(name: &str, value: f64) -> Result<(), clap::Error> {
    if value.is_finite() && value >= 0.0 {
        return Ok(());
    }
    Err(cli_value_error(format!(
        "{name} must be a finite number greater than or equal to 0"
    )))
}

fn validate_positive(name: &str, value: f64) -> Result<(), clap::Error> {
    if value.is_finite() && value > 0.0 {
        return Ok(());
    }
    Err(cli_value_error(format!(
        "{name} must be a finite number greater than 0"
    )))
}

fn reject_root_output(
    root: &OutputArgs,
    allow_summary: bool,
    allow_top: bool,
) -> Result<(), clap::Error> {
    let unsupported = [
        (root.summary && !allow_summary, "--summary"),
        (root.sort.is_some(), "--sort"),
        (root.top.is_some() && !allow_top, "--top"),
        (root.by_file, "--by-file"),
        (root.by_dir, "--by-dir"),
        (root.dir_depth.is_some(), "--dir-depth"),
        (root.tokens, "--tokens"),
    ]
    .into_iter()
    .find_map(|(specified, name)| specified.then_some(name));

    if let Some(name) = unsupported {
        return Err(cli_argument_error(format!(
            "{name} is not supported by this subcommand"
        )));
    }
    Ok(())
}

impl FilterArgs {
    fn first_specified(&self) -> Option<&'static str> {
        [
            (self.lang.is_some(), "--lang"),
            (self.exclude.is_some(), "--exclude"),
            (self.exclude_files.is_some(), "--exclude-files"),
            (self.include_files.is_some(), "--include-files"),
            (self.min_lines.is_some(), "--min-lines"),
            (self.max_lines.is_some(), "--max-lines"),
            (self.depth.is_some(), "--depth"),
            (self.count_as.is_some(), "--count-as"),
            (self.all, "--all"),
            (self.no_gitignore, "--no-gitignore"),
            (self.no_smart_exclude, "--no-smart-exclude"),
            (self.no_duplicates, "--no-duplicates"),
            (self.no_min_gen, "--no-min-gen"),
            (self.no_linguist, "--no-linguist"),
        ]
        .into_iter()
        .find_map(|(specified, name)| specified.then_some(name))
    }

    fn inherit(&mut self, root: &Self) {
        self.lang = self.lang.take().or_else(|| root.lang.clone());
        self.exclude = self.exclude.take().or_else(|| root.exclude.clone());
        self.exclude_files = self
            .exclude_files
            .take()
            .or_else(|| root.exclude_files.clone());
        self.include_files = self
            .include_files
            .take()
            .or_else(|| root.include_files.clone());
        self.min_lines = self.min_lines.or(root.min_lines);
        self.max_lines = self.max_lines.or(root.max_lines);
        self.depth = self.depth.or(root.depth);
        self.count_as = self.count_as.take().or_else(|| root.count_as.clone());
        self.all |= root.all;
        self.no_gitignore |= root.no_gitignore;
        self.no_smart_exclude |= root.no_smart_exclude;
        self.no_duplicates |= root.no_duplicates;
        self.no_min_gen |= root.no_min_gen;
        self.no_linguist |= root.no_linguist;
    }
}

impl InsightOutputArgs {
    fn inherit(
        &mut self,
        root: &OutputArgs,
        allow_summary: bool,
        allow_top: bool,
    ) -> Result<(), clap::Error> {
        reject_root_output(root, allow_summary, allow_top)?;
        self.format = self.format.or(root.format);
        if self.output_file.is_none() {
            self.output_file.clone_from(&root.output_file);
        }
        self.quiet |= root.quiet;
        self.top = self.top.or(root.top);
        Ok(())
    }

    pub fn to_output_args(&self) -> OutputArgs {
        OutputArgs {
            format: self.format,
            output_file: self.output_file.clone(),
            quiet: self.quiet,
            top: self.top,
            ..Default::default()
        }
    }
}

impl BasicOutputArgs {
    fn inherit(&mut self, root: &OutputArgs) -> Result<(), clap::Error> {
        reject_root_output(root, false, false)?;
        self.format = self.format.or(root.format);
        if self.output_file.is_none() {
            self.output_file.clone_from(&root.output_file);
        }
        self.quiet |= root.quiet;
        Ok(())
    }

    pub fn to_output_args(&self) -> OutputArgs {
        OutputArgs {
            format: self.format,
            output_file: self.output_file.clone(),
            quiet: self.quiet,
            ..Default::default()
        }
    }
}

impl TrendOutputArgs {
    fn inherit(&mut self, root: &OutputArgs) -> Result<(), clap::Error> {
        reject_root_output(root, false, false)?;
        if self.format.is_none() {
            self.format = root
                .format
                .map(NonSarifOutputFormatArg::try_from)
                .transpose()?;
        }
        if self.output_file.is_none() {
            self.output_file.clone_from(&root.output_file);
        }
        self.quiet |= root.quiet;
        Ok(())
    }

    pub fn to_output_args(&self) -> OutputArgs {
        OutputArgs {
            format: self.format.map(OutputFormatArg::from),
            output_file: self.output_file.clone(),
            quiet: self.quiet,
            ..Default::default()
        }
    }
}

impl EstimateOutputArgs {
    fn inherit(&mut self, root: &OutputArgs) -> Result<(), clap::Error> {
        reject_root_output(root, true, true)?;
        if self.format.is_none() {
            self.format = root
                .format
                .map(NonSarifOutputFormatArg::try_from)
                .transpose()?;
        }
        if self.output_file.is_none() {
            self.output_file.clone_from(&root.output_file);
        }
        self.summary |= root.summary;
        self.quiet |= root.quiet;
        self.top = self.top.or(root.top);
        Ok(())
    }

    pub fn to_output_args(&self) -> OutputArgs {
        OutputArgs {
            format: self.format.map(OutputFormatArg::from),
            output_file: self.output_file.clone(),
            summary: self.summary,
            quiet: self.quiet,
            top: self.top,
            ..Default::default()
        }
    }
}

impl OutputArgs {
    fn first_specified(&self) -> Option<&'static str> {
        [
            (self.format.is_some(), "--format"),
            (self.output_file.is_some(), "--output-file"),
            (self.summary, "--summary"),
            (self.quiet, "--quiet"),
            (self.sort.is_some(), "--sort"),
            (self.top.is_some(), "--top"),
            (self.by_file, "--by-file"),
            (self.by_dir, "--by-dir"),
            (self.dir_depth.is_some(), "--dir-depth"),
            (self.tokens, "--tokens"),
        ]
        .into_iter()
        .find_map(|(specified, name)| specified.then_some(name))
    }
}

impl From<NonSarifOutputFormatArg> for OutputFormatArg {
    fn from(format: NonSarifOutputFormatArg) -> Self {
        match format {
            NonSarifOutputFormatArg::Console => Self::Console,
            NonSarifOutputFormatArg::Json => Self::Json,
            NonSarifOutputFormatArg::Csv => Self::Csv,
            NonSarifOutputFormatArg::Markdown => Self::Markdown,
            NonSarifOutputFormatArg::Html => Self::Html,
            NonSarifOutputFormatArg::Openmetrics => Self::Openmetrics,
            NonSarifOutputFormatArg::Badge => Self::Badge,
        }
    }
}

impl TryFrom<OutputFormatArg> for NonSarifOutputFormatArg {
    type Error = clap::Error;

    fn try_from(format: OutputFormatArg) -> Result<Self, Self::Error> {
        match format {
            OutputFormatArg::Console => Ok(Self::Console),
            OutputFormatArg::Json => Ok(Self::Json),
            OutputFormatArg::Csv => Ok(Self::Csv),
            OutputFormatArg::Markdown => Ok(Self::Markdown),
            OutputFormatArg::Html => Ok(Self::Html),
            OutputFormatArg::Openmetrics => Ok(Self::Openmetrics),
            OutputFormatArg::Badge => Ok(Self::Badge),
            OutputFormatArg::Sarif => Err(cli_argument_error(
                "SARIF output is not supported by this subcommand",
            )),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputTargetArg {
    pub format: OutputFormatArg,
    pub file: PathBuf,
}

impl std::str::FromStr for OutputTargetArg {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let invalid = || {
            format!(
                "invalid output target '{value}'; expected FORMAT=FILE (for example json=health.json)"
            )
        };
        let (format, file) = value.split_once('=').ok_or_else(invalid)?;
        if format.is_empty() || file.is_empty() {
            return Err(invalid());
        }
        let format = OutputFormatArg::from_str(format, false).map_err(|_| invalid())?;
        Ok(Self {
            format,
            file: PathBuf::from(file),
        })
    }
}

/// User-selectable health scoring pipeline.
#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum HealthModelArg {
    V1,
    V2,
}

impl From<HealthModelArg> for codelens_core::insight::scoring::HealthModelVersion {
    fn from(arg: HealthModelArg) -> Self {
        match arg {
            HealthModelArg::V1 => Self::V1,
            HealthModelArg::V2 => Self::V2,
        }
    }
}

/// Sort order argument.
#[derive(ValueEnum, Clone, Copy, Debug, Default)]
pub enum SortByArg {
    #[default]
    Lines,
    Files,
    Code,
    Name,
    Size,
}

impl From<OutputFormatArg> for codelens_core::config::OutputFormatType {
    fn from(arg: OutputFormatArg) -> Self {
        match arg {
            OutputFormatArg::Console => Self::Console,
            OutputFormatArg::Json => Self::Json,
            OutputFormatArg::Csv => Self::Csv,
            OutputFormatArg::Markdown => Self::Markdown,
            OutputFormatArg::Html => Self::Html,
            OutputFormatArg::Openmetrics => Self::OpenMetrics,
            OutputFormatArg::Badge => Self::Badge,
            OutputFormatArg::Sarif => Self::Sarif,
        }
    }
}

impl From<SortByArg> for codelens_core::config::SortBy {
    fn from(arg: SortByArg) -> Self {
        match arg {
            SortByArg::Lines => Self::Lines,
            SortByArg::Files => Self::Files,
            SortByArg::Code => Self::Code,
            SortByArg::Name => Self::Name,
            SortByArg::Size => Self::Size,
        }
    }
}

impl From<ProjectTypeArg> for codelens_core::ProjectType {
    fn from(arg: ProjectTypeArg) -> Self {
        match arg {
            ProjectTypeArg::Organic => Self::Organic,
            ProjectTypeArg::SemiDetached => Self::SemiDetached,
            ProjectTypeArg::Embedded => Self::Embedded,
        }
    }
}

// ANSI: \x1b[1;32m = bold green, \x1b[1;36m = bold cyan, \x1b[2m = dim, \x1b[0m = reset
const EXAMPLES: &str = "\
\x1b[1;32mExamples:\x1b[0m
  \x1b[1;36mcodelens\x1b[0m                        \x1b[2m# Analyze current directory\x1b[0m
  \x1b[1;36mcodelens src tests\x1b[0m              \x1b[2m# Analyze multiple directories\x1b[0m
  \x1b[1;36mcodelens -l rust,go\x1b[0m             \x1b[2m# Only count Rust and Go files\x1b[0m
  \x1b[1;36mcodelens -f json -O stats.json\x1b[0m  \x1b[2m# Output JSON to file\x1b[0m
  \x1b[1;36mcodelens --exclude vendor,dist\x1b[0m  \x1b[2m# Exclude directories\x1b[0m
  \x1b[1;36mcodelens --top 20 --sort code\x1b[0m   \x1b[2m# Show top 20 by code lines\x1b[0m
  \x1b[1;36mcodelens --list-languages\x1b[0m       \x1b[2m# List supported languages\x1b[0m
  \x1b[1;36mcodelens --no-dup-scan\x1b[0m          \x1b[2m# Skip duplication scan (saves memory)\x1b[0m
  \x1b[1;36mcodelens --languages-file my.toml\x1b[0m  \x1b[2m# Custom language definitions\x1b[0m

\x1b[1;32mHealth\x1b[0m \x1b[2m(code health score):\x1b[0m
  \x1b[1;36mcodelens health .\x1b[0m               \x1b[2m# Health report for current directory\x1b[0m
  \x1b[1;36mcodelens health src -f json\x1b[0m     \x1b[2m# Health report in JSON format\x1b[0m
  \x1b[1;36mcodelens health . --top 20\x1b[0m      \x1b[2m# Show top 20 worst files/directories\x1b[0m
  \x1b[1;36mcodelens health . --health-model v2\x1b[0m  \x1b[2m# Use file-first scoring\x1b[0m

\x1b[1;32mHotspot\x1b[0m \x1b[2m(churn x complexity):\x1b[0m
  \x1b[1;36mcodelens hotspot .\x1b[0m              \x1b[2m# Hotspots in last 90 days (default)\x1b[0m
  \x1b[1;36mcodelens hotspot . --since 30d\x1b[0m  \x1b[2m# Hotspots in last 30 days\x1b[0m
  \x1b[1;36mcodelens hotspot . --since 6m\x1b[0m   \x1b[2m# Hotspots in last 6 months\x1b[0m
  \x1b[1;36mcodelens hotspot . --top 5\x1b[0m      \x1b[2m# Show top 5 hotspots\x1b[0m

\x1b[1;32mCoupling\x1b[0m \x1b[2m(files changing together):\x1b[0m
  \x1b[1;36mcodelens coupling .\x1b[0m             \x1b[2m# Coupled pairs, tests excluded by default\x1b[0m
  \x1b[1;36mcodelens coupling . --include-tests\x1b[0m  \x1b[2m# Include test files\x1b[0m
  \x1b[1;36mcodelens coupling . --for src/api.rs\x1b[0m  \x1b[2m# Files coupled to one file\x1b[0m

\x1b[1;32mDiff\x1b[0m \x1b[2m(compare two git refs):\x1b[0m
  \x1b[1;36mcodelens diff main\x1b[0m              \x1b[2m# main vs working tree\x1b[0m
  \x1b[1;36mcodelens diff v1.0..v2.0\x1b[0m        \x1b[2m# Two refs\x1b[0m
  \x1b[1;36mcodelens diff main --fail-on-regression\x1b[0m  \x1b[2m# Gate CI on health regressions\x1b[0m
  \x1b[1;36mcodelens diff main --health-model v2\x1b[0m  \x1b[2m# Compare with file-first scoring\x1b[0m

\x1b[1;32mTrend\x1b[0m \x1b[2m(snapshot comparison):\x1b[0m
  \x1b[1;36mcodelens trend --save\x1b[0m           \x1b[2m# Save a snapshot\x1b[0m
  \x1b[1;36mcodelens trend --save --label v1.0\x1b[0m  \x1b[2m# Save with label\x1b[0m
  \x1b[1;36mcodelens trend\x1b[0m                  \x1b[2m# Compare latest two snapshots\x1b[0m
  \x1b[1;36mcodelens trend --list\x1b[0m           \x1b[2m# List all snapshots\x1b[0m
  \x1b[1;36mcodelens trend --compare latest~2 latest\x1b[0m  \x1b[2m# Compare specific snapshots\x1b[0m

\x1b[1;32mEstimate\x1b[0m \x1b[2m(cost estimation):\x1b[0m
  \x1b[1;36mcodelens estimate .\x1b[0m                       \x1b[2m# All models comparison (default)\x1b[0m
  \x1b[1;36mcodelens estimate . --model cocomo-basic\x1b[0m   \x1b[2m# Single model with details\x1b[0m
  \x1b[1;36mcodelens estimate . --model cocomo2\x1b[0m        \x1b[2m# COCOMO II model\x1b[0m
  \x1b[1;36mcodelens estimate . --model putnam --ck 11000\x1b[0m  \x1b[2m# Putnam with custom Ck\x1b[0m
  \x1b[1;36mcodelens estimate . --model locomo\x1b[0m         \x1b[2m# LLM generation cost\x1b[0m
  \x1b[1;36mcodelens estimate . --avg-wage 100000\x1b[0m      \x1b[2m# Custom salary\x1b[0m
";

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn no_dup_scan_help_matches_rendered_behavior() {
        // No formatter renders a "not measured" placeholder: with
        // --no-dup-scan the Duplication dimension is simply omitted
        // from the health report. Help must not promise otherwise.
        let help = Cli::command().render_long_help().to_string();
        assert!(
            !help.contains("not measured"),
            "--no-dup-scan help must not promise a \"not measured\" rendering"
        );
        assert!(
            help.contains("omitted"),
            "--no-dup-scan help should say the Duplication dimension is omitted"
        );
    }

    #[test]
    fn health_model_accepts_only_supported_versions() {
        let cli = Cli::try_parse_validated_from(["codelens", "--health-model", "v1"]).unwrap();
        assert_eq!(cli.advanced.health_model, Some(HealthModelArg::V1));

        let cli =
            Cli::try_parse_validated_from(["codelens", "health", ".", "--health-model", "v2"])
                .unwrap();
        assert_eq!(cli.advanced.health_model, Some(HealthModelArg::V2));

        let error = Cli::try_parse_from(["codelens", "--health-model", "future"])
            .unwrap_err()
            .to_string();
        assert!(error.contains("v1"));
        assert!(error.contains("v2"));
    }

    #[test]
    fn health_model_help_names_affected_surfaces() {
        let help = Cli::command().render_long_help().to_string();

        assert!(help.contains("default report, health, diff, and MCP"));
        assert!(help.contains("V1 remains the default for compatibility"));
        assert!(help.contains("Other subcommands are unaffected"));
        assert!(help.contains("health . --health-model v2"));
        assert!(help.contains("diff main --health-model v2"));
    }

    #[test]
    fn health_gate_help_explains_insufficient_data_behavior() {
        let mut command = Cli::command();
        let help = command
            .find_subcommand_mut("health")
            .unwrap()
            .render_long_help()
            .to_string();

        assert!(help.contains("insufficient-data estimates also fail"));
        assert!(help.contains("comparison has insufficient v2 data"));
    }

    #[test]
    fn health_emit_accepts_multiple_format_file_targets() {
        let cli = Cli::try_parse_from([
            "codelens",
            "health",
            ".",
            "--emit",
            "json=health.json",
            "--emit",
            "badge=badge.json",
        ])
        .unwrap();
        let Some(Command::Health(args)) = cli.command else {
            panic!("expected health command");
        };

        assert_eq!(args.emit.len(), 2);
        assert_eq!(args.emit[0].format, OutputFormatArg::Json);
        assert_eq!(args.emit[0].file, PathBuf::from("health.json"));
        assert_eq!(args.emit[1].format, OutputFormatArg::Badge);
        assert_eq!(args.emit[1].file, PathBuf::from("badge.json"));
    }

    #[test]
    fn health_emit_rejects_missing_format_or_file() {
        for target in ["json", "=health.json", "json="] {
            let error = Cli::try_parse_from(["codelens", "health", ".", "--emit", target])
                .unwrap_err()
                .to_string();
            assert!(error.contains("FORMAT=FILE"), "unexpected error: {error}");
        }
    }

    #[test]
    fn shared_filter_and_output_options_work_before_or_after_subcommand() {
        for argv in [
            vec![
                "codelens", "-f", "json", "--quiet", "--lang", "rust", "health", ".",
            ],
            vec![
                "codelens", "health", ".", "-f", "json", "--quiet", "--lang", "rust",
            ],
        ] {
            let cli = Cli::try_parse_validated_from(argv).unwrap();
            let Command::Health(args) = cli.command.unwrap() else {
                panic!("expected health command");
            };
            assert_eq!(args.filter.lang, Some(vec!["rust".to_string()]));
            assert_eq!(args.output.format, Some(OutputFormatArg::Json));
            assert!(args.output.quiet);
        }
    }

    #[test]
    fn malformed_count_as_mappings_are_rejected_in_every_position() {
        for argv in [
            vec!["codelens", "--count-as", "invalid"],
            vec!["codelens", "--count-as", ":rust"],
            vec!["codelens", "health", ".", "--count-as", "rs:"],
            vec![
                "codelens",
                "--count-as",
                "jsp:html,invalid",
                "estimate",
                ".",
            ],
        ] {
            let error = Cli::try_parse_validated_from(argv).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::ValueValidation);
            assert!(error.to_string().contains("--count-as"));
        }

        Cli::try_parse_validated_from([
            "codelens",
            "health",
            ".",
            "--count-as",
            "jsp:html,tpl:php",
        ])
        .unwrap();
    }

    #[test]
    fn line_filters_reject_an_inverted_range() {
        for argv in [
            vec!["codelens", "--min-lines", "100", "--max-lines", "10"],
            vec![
                "codelens",
                "health",
                ".",
                "--min-lines",
                "100",
                "--max-lines",
                "10",
            ],
        ] {
            let error = Cli::try_parse_validated_from(argv).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::ValueValidation);
            assert!(error.to_string().contains("cannot be greater"));
        }
    }

    #[test]
    fn coupling_rejects_invalid_thresholds() {
        for argument in [
            "--min-shared=0",
            "--min-coupling=-1",
            "--min-coupling=101",
            "--min-coupling=NaN",
            "--max-changeset=0",
        ] {
            let error =
                Cli::try_parse_validated_from(["codelens", "coupling", argument]).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::ValueValidation);
        }

        for percentage in ["0", "100"] {
            Cli::try_parse_validated_from(["codelens", "coupling", "--min-coupling", percentage])
                .unwrap();
        }
    }

    #[test]
    fn directory_output_depth_requires_a_positive_tree_depth() {
        for argv in [
            vec!["codelens", "--dir-depth", "0", "--by-dir"],
            vec!["codelens", "--dir-depth", "2"],
        ] {
            assert!(Cli::try_parse_validated_from(argv).is_err());
        }

        Cli::try_parse_validated_from(["codelens", "--dir-depth", "2", "--by-dir"]).unwrap();
    }

    #[test]
    fn root_only_output_options_are_rejected_for_subcommands() {
        for flag in ["--by-file", "--by-dir", "--tokens", "--summary"] {
            let error = Cli::try_parse_validated_from(["codelens", flag, "health", "."])
                .unwrap_err()
                .to_string();
            assert!(error.contains("not supported"), "unexpected error: {error}");
        }
    }

    #[test]
    fn root_paths_cannot_precede_a_subcommand() {
        let error = Cli::try_parse_validated_from(["codelens", "src", "health"])
            .unwrap_err()
            .to_string();
        assert!(error.contains("PATHS must follow the subcommand"));

        let help = Cli::command().render_long_help().to_string();
        assert!(!help.contains("[PATHS]... [COMMAND]"));
        assert!(help.contains("codelens [OPTIONS] <COMMAND>"));
    }

    #[test]
    fn trend_modes_are_exclusive_and_label_requires_save() {
        for argv in [
            vec!["codelens", "trend", "--save", "--list"],
            vec![
                "codelens",
                "trend",
                "--save",
                "--compare",
                "latest~1",
                "latest",
            ],
            vec!["codelens", "trend", "--label", "release"],
        ] {
            assert!(Cli::try_parse_validated_from(argv).is_err());
        }
    }

    #[test]
    fn trend_only_accepts_multiple_analysis_paths_when_saving() {
        for argv in [
            vec!["codelens", "trend", "first", "second"],
            vec!["codelens", "trend", "first", "second", "--list"],
            vec![
                "codelens",
                "trend",
                "first",
                "second",
                "--compare",
                "latest~1",
                "latest",
            ],
        ] {
            let error = Cli::try_parse_validated_from(argv).unwrap_err();
            assert!(error.to_string().contains("accept one project root"));
        }

        Cli::try_parse_validated_from(["codelens", "trend", "first", "second", "--save"]).unwrap();
    }

    #[test]
    fn trend_rejects_mode_specific_options_in_the_wrong_mode() {
        for argv in [
            vec!["codelens", "trend", "--lang", "rust"],
            vec!["codelens", "trend", "--list", "--threads", "2"],
            vec!["codelens", "-f", "json", "trend", "--save"],
            vec!["codelens", "trend", "--save", "-O", "snapshot.json"],
            vec!["codelens", "trend", "--list", "--config", "custom.toml"],
        ] {
            assert!(Cli::try_parse_validated_from(argv).is_err());
        }

        Cli::try_parse_validated_from(["codelens", "trend", "--save", "--lang", "rust", "--quiet"])
            .unwrap();
        Cli::try_parse_validated_from([
            "codelens",
            "trend",
            "--compare",
            "latest~1",
            "latest",
            "-f",
            "json",
            "-O",
            "trend.json",
            "--quiet",
        ])
        .unwrap();
    }

    #[test]
    fn estimate_detail_controls_require_a_single_model() {
        for flag in ["--summary", "--top"] {
            let mut argv = vec!["codelens", "estimate", flag];
            if flag == "--top" {
                argv.push("5");
            }
            assert!(Cli::try_parse_validated_from(argv).is_err());
        }

        Cli::try_parse_validated_from([
            "codelens",
            "estimate",
            "--model",
            "locomo",
            "--summary",
            "--top",
            "5",
        ])
        .unwrap();
    }

    #[test]
    fn estimate_rejects_parameters_that_do_not_affect_the_selected_model() {
        for argv in [
            vec!["codelens", "estimate", "--model", "locomo", "--ck", "1"],
            vec!["codelens", "estimate", "--model", "putnam", "--eaf", "2"],
            vec![
                "codelens",
                "estimate",
                "--model",
                "cocomo-basic",
                "--sf-sum",
                "20",
            ],
            vec![
                "codelens",
                "estimate",
                "--model",
                "cocomo2",
                "--project-type",
                "embedded",
            ],
        ] {
            let error = Cli::try_parse_validated_from(argv).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::ArgumentConflict);
            assert!(error
                .to_string()
                .contains("is not used by estimate --model"));
        }

        Cli::try_parse_validated_from([
            "codelens",
            "estimate",
            "--model",
            "all",
            "--project-type",
            "embedded",
            "--eaf",
            "2",
            "--sf-sum",
            "20",
            "--ck",
            "9000",
            "--d0",
            "20",
            "--locomo-preset",
            "large",
        ])
        .unwrap();
    }

    #[test]
    fn estimate_rejects_invalid_numeric_values_during_parsing() {
        for (flag, value) in [
            ("--avg-wage", "-1"),
            ("--overhead", "NaN"),
            ("--eaf", "0"),
            ("--sf-sum", "-1"),
            ("--ck", "0"),
            ("--d0", "inf"),
            ("--llm-input-price", "-1"),
            ("--llm-output-price", "NaN"),
            ("--llm-tps", "0"),
        ] {
            let argument = format!("{flag}={value}");
            let error = Cli::try_parse_validated_from(["codelens", "estimate", argument.as_str()])
                .unwrap_err();

            assert_eq!(error.kind(), ErrorKind::ValueValidation);
            assert!(
                error.to_string().contains(flag),
                "unexpected error for {argument}: {error}"
            );
        }
    }

    #[test]
    fn estimate_accepts_zero_cost_inputs_but_requires_positive_rates() {
        Cli::try_parse_validated_from([
            "codelens",
            "estimate",
            "--avg-wage=0",
            "--overhead=0",
            "--llm-input-price=0",
            "--llm-output-price=0",
        ])
        .unwrap();
    }

    #[cfg(feature = "mcp")]
    #[test]
    fn mcp_rejects_report_output_options() {
        let error = Cli::try_parse_validated_from(["codelens", "--quiet", "mcp"])
            .unwrap_err()
            .to_string();
        assert!(error.contains("not supported"));
    }

    #[cfg(feature = "mcp")]
    #[test]
    fn mcp_accepts_filters_and_health_model_before_or_after_subcommand() {
        for argv in [
            vec!["codelens", "--lang", "rust", "--health-model", "v2", "mcp"],
            vec!["codelens", "mcp", "--lang", "rust", "--health-model", "v2"],
        ] {
            let parsed = Cli::try_parse_validated_from(argv).unwrap();
            let Command::Mcp(args) = parsed.command.unwrap() else {
                panic!("expected mcp command");
            };
            assert_eq!(args.filter.lang, Some(vec!["rust".to_string()]));
            assert_eq!(parsed.advanced.health_model, Some(HealthModelArg::V2));
        }

        let mut command = Cli::command();
        let help = command
            .find_subcommand_mut("mcp")
            .unwrap()
            .render_long_help()
            .to_string();
        assert!(help.contains("--lang"));
        assert!(help.contains("--health-model"));
        assert!(!help.contains("--format"));
        for tool in [
            "repo_overview",
            "code_health",
            "hotspots",
            "change_coupling",
            "file_metrics",
        ] {
            assert!(help.contains(tool), "missing MCP tool: {tool}");
        }
    }

    #[test]
    fn list_languages_accepts_config_but_rejects_analysis_options() {
        for argv in [
            vec!["codelens", "--quiet", "--list-languages"],
            vec!["codelens", "src", "--list-languages"],
            vec!["codelens", "--list-languages", "health"],
            vec!["codelens", "--threads", "2", "--list-languages"],
        ] {
            assert!(Cli::try_parse_validated_from(argv).is_err());
        }

        for argv in [
            vec![
                "codelens",
                "--languages-file",
                "custom.toml",
                "--list-languages",
            ],
            vec!["codelens", "--config", "custom.toml", "--list-languages"],
            vec!["codelens", "--no-config", "--list-languages"],
        ] {
            Cli::try_parse_validated_from(argv).unwrap();
        }
    }

    #[test]
    fn trend_and_estimate_reject_sarif_during_parsing() {
        for argv in [
            vec!["codelens", "trend", "-f", "sarif"],
            vec!["codelens", "estimate", "-f", "sarif"],
            vec!["codelens", "-f", "sarif", "trend"],
            vec!["codelens", "-f", "sarif", "estimate"],
        ] {
            let error = Cli::try_parse_validated_from(argv).unwrap_err().to_string();
            assert!(
                error.to_lowercase().contains("sarif"),
                "unexpected error: {error}"
            );
        }
    }

    #[test]
    fn subcommand_help_only_lists_effective_output_options() {
        let mut command = Cli::command();
        let health = command
            .find_subcommand_mut("health")
            .unwrap()
            .render_long_help()
            .to_string();
        assert!(health.contains("reported directories and files"));
        for unsupported in ["--by-file", "--by-dir", "--dir-depth", "--tokens", "--sort"] {
            assert!(
                !health.contains(unsupported),
                "health advertised {unsupported}"
            );
        }

        let hotspot = command
            .find_subcommand_mut("hotspot")
            .unwrap()
            .render_long_help()
            .to_string();
        assert!(hotspot.contains("at most 10 files"));
        assert!(hotspot.contains("at most 5 functions per file"));

        for name in ["trend", "estimate"] {
            let help = command
                .find_subcommand_mut(name)
                .unwrap()
                .render_long_help()
                .to_string();
            assert!(!help.contains("sarif"), "{name} advertised SARIF");
        }
    }

    #[test]
    fn help_describes_path_inputs_and_quiet_stderr_behavior() {
        let root = Cli::command().render_long_help().to_string();
        assert!(root.contains("Files or directories to analyze"));
        assert!(root.contains("warnings and errors still use stderr"));

        let mut command = Cli::command();
        for name in ["health", "hotspot", "coupling", "estimate"] {
            let help = command
                .find_subcommand_mut(name)
                .unwrap()
                .render_long_help()
                .to_string();
            assert!(
                help.contains("Files or directories to analyze"),
                "{name} did not describe file inputs"
            );
            assert!(
                help.contains("warnings and errors still use stderr"),
                "{name} did not describe quiet mode"
            );
        }

        for name in ["diff", "trend"] {
            let help = command
                .find_subcommand_mut(name)
                .unwrap()
                .render_long_help()
                .to_string();
            assert!(
                help.contains("warnings and errors still use stderr"),
                "{name} did not describe quiet mode"
            );
        }
    }
}
