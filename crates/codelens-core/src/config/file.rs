//! Configuration file loading.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::insight::scoring::HealthModelVersion;

use super::{Config, OutputFormatType, SortBy};

/// Partially-specified configuration loaded from a config file.
///
/// Every field is `Option`: `None` means "not specified in the file", so the
/// value can fall back to CLI arguments or built-in defaults during merging.
#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct PartialConfig {
    /// Exclude patterns.
    pub excludes: Option<String>,
    /// Include patterns.
    pub includes: Option<String>,
    /// Exclude file regex.
    pub exclude_files: Option<String>,
    /// Include file regex.
    pub include_files: Option<String>,
    /// Exclude directory regex.
    pub exclude_dirs: Option<String>,
    /// Target languages.
    pub lang: Option<String>,
    /// Extension → language mappings, e.g. "jsp:html,tpl:php".
    pub count_as: Option<String>,
    /// Custom language definitions file.
    pub languages_file: Option<PathBuf>,
    /// Skip line-level duplication collection.
    pub no_dup_scan: Option<bool>,
    /// Health scoring pipeline (`v1` or `v2`).
    pub health_model: Option<HealthModelVersion>,
    /// Minimum lines.
    pub min_lines: Option<usize>,
    /// Maximum lines.
    pub max_lines: Option<usize>,
    /// Output format.
    pub output: Option<String>,
    /// Output file.
    pub output_file: Option<String>,
    /// Number of threads.
    pub threads: Option<usize>,
    /// Maximum depth.
    pub depth: Option<usize>,
    /// Sort by.
    pub sort: Option<String>,
    /// Top N results.
    pub top: Option<usize>,
    /// Removed config key retained in the public struct for API compatibility.
    pub git_info: Option<bool>,
    /// Use gitignore.
    pub no_gitignore: Option<bool>,
    /// Use smart exclude.
    pub no_smart_exclude: Option<bool>,
    /// Removed config key retained in the public struct for API compatibility.
    pub parallel: Option<bool>,
    /// Summary only.
    pub summary: Option<bool>,
    /// Per-file statistics.
    pub by_file: Option<bool>,
    /// Removed config key retained in the public struct for API compatibility.
    pub verbose: Option<bool>,
    /// Quiet mode.
    pub quiet: Option<bool>,
}

impl PartialConfig {
    /// Apply every specified (non-`None`) field onto `config`, leaving
    /// unspecified fields untouched.
    pub fn apply_to(&self, config: &mut Config) {
        if let Some(threads) = self.threads {
            config.walker.threads = threads;
        }
        if let Some(no_gitignore) = self.no_gitignore {
            config.walker.use_gitignore = !no_gitignore;
        }
        if let Some(depth) = self.depth {
            config.walker.max_depth = (depth > 0).then_some(depth);
        }

        if let Some(ref v) = self.excludes {
            config.filter.excludes = parse_comma_list(v);
        }
        if let Some(ref v) = self.includes {
            config.filter.includes = parse_comma_list(v);
        }
        if let Some(ref v) = self.exclude_files {
            config.filter.exclude_files = parse_comma_list(v);
        }
        if let Some(ref v) = self.include_files {
            config.filter.include_files = parse_comma_list(v);
        }
        if let Some(ref v) = self.exclude_dirs {
            config.filter.exclude_dirs = parse_comma_list(v);
        }
        if let Some(ref v) = self.lang {
            config.filter.languages = parse_comma_list(v);
        }
        if let Some(ref v) = self.count_as {
            config.count_as = parse_count_as_list(v);
        }
        if let Some(ref v) = self.languages_file {
            config.languages_file = Some(v.clone());
        }
        if let Some(no_dup_scan) = self.no_dup_scan {
            config.no_dup_scan = no_dup_scan;
        }
        if let Some(health_model) = self.health_model {
            config.health_model = health_model;
        }
        if let Some(min_lines) = self.min_lines {
            config.filter.min_lines = Some(min_lines);
        }
        if let Some(max_lines) = self.max_lines {
            config.filter.max_lines = Some(max_lines);
        }
        if let Some(no_smart_exclude) = self.no_smart_exclude {
            config.filter.smart_exclude = !no_smart_exclude;
        }

        if let Some(ref v) = self.output {
            config.output.format = parse_format(v);
        }
        if let Some(ref v) = self.output_file {
            config.output.file = Some(v.into());
        }
        if let Some(ref v) = self.sort {
            config.output.sort_by = parse_sort(v);
        }
        if let Some(top) = self.top {
            config.output.top_n = Some(top);
        }
        if let Some(summary) = self.summary {
            config.output.summary_only = summary;
        }
        if let Some(by_file) = self.by_file {
            config.output.by_file = by_file;
        }
        if let Some(quiet) = self.quiet {
            config.output.quiet = quiet;
        }
    }
}

/// Load a partial configuration from a TOML file.
pub fn load_config_file(path: &Path) -> Result<PartialConfig> {
    let content = std::fs::read_to_string(path).map_err(|e| Error::FileRead {
        path: path.to_path_buf(),
        source: e,
    })?;

    let mut partial: PartialConfig = toml::from_str(&content).map_err(|e| Error::ConfigParse {
        path: path.to_path_buf(),
        source: e,
    })?;
    validate_config(path, &partial)?;

    // A relative languages_file resolves against the config file's
    // directory, not the process CWD, so the config keeps working no
    // matter where the tool is invoked from. `join` passes absolute
    // paths through untouched. (The --languages-file CLI flag is not
    // affected: it never goes through this loader.)
    if let Some(languages_file) = partial.languages_file.take() {
        let config_dir = path.parent().unwrap_or_else(|| Path::new(""));
        partial.languages_file = Some(config_dir.join(languages_file));
    }

    Ok(partial)
}

fn validate_config(path: &Path, partial: &PartialConfig) -> Result<()> {
    if partial.git_info.is_some() {
        return Err(config_parse_error(
            path,
            "'git_info' is no longer supported because it never affected output".to_string(),
        ));
    }
    if partial.verbose.is_some() {
        return Err(config_parse_error(
            path,
            "'verbose' is no longer supported because it never produced diagnostic events"
                .to_string(),
        ));
    }
    if partial.parallel.is_some() {
        return Err(config_parse_error(
            path,
            "'parallel' is no longer supported because traversal is always parallel; use 'threads' to control concurrency".to_string(),
        ));
    }

    if let (Some(minimum), Some(maximum)) = (partial.min_lines, partial.max_lines) {
        if minimum > maximum {
            return Err(config_parse_error(
                path,
                format!("'min_lines' ({minimum}) cannot be greater than 'max_lines' ({maximum})"),
            ));
        }
    }

    if let Some(output) = partial.output.as_deref() {
        if !matches!(
            output,
            "console"
                | "json"
                | "csv"
                | "markdown"
                | "md"
                | "html"
                | "openmetrics"
                | "badge"
                | "sarif"
        ) {
            return Err(config_value_error(
                path,
                "output",
                output,
                "console, json, csv, markdown, md, html, openmetrics, badge, or sarif",
            ));
        }
    }

    if let Some(sort) = partial.sort.as_deref() {
        if !matches!(sort, "lines" | "files" | "code" | "name" | "size") {
            return Err(config_value_error(
                path,
                "sort",
                sort,
                "lines, files, code, name, or size",
            ));
        }
    }

    if let Some(count_as) = partial.count_as.as_deref() {
        for mapping in count_as.split(',') {
            let Some((extension, language)) = mapping.split_once(':') else {
                return Err(config_parse_error(
                    path,
                    format!(
                        "invalid value '{mapping}' for 'count_as': expected EXTENSION:LANGUAGE"
                    ),
                ));
            };
            if extension.trim().is_empty() || language.trim().is_empty() {
                return Err(config_parse_error(
                    path,
                    format!(
                        "invalid value '{mapping}' for 'count_as': extension and language must not be empty"
                    ),
                ));
            }
        }
    }

    Ok(())
}

fn config_value_error(path: &Path, field: &str, value: &str, expected: &str) -> Error {
    config_parse_error(
        path,
        format!("invalid value '{value}' for '{field}': expected {expected}"),
    )
}

fn config_parse_error(path: &Path, message: String) -> Error {
    Error::ConfigParse {
        path: path.to_path_buf(),
        source: <toml::de::Error as serde::de::Error>::custom(message),
    }
}

fn parse_comma_list(s: &str) -> Vec<String> {
    s.split(',').map(|p| p.trim().to_string()).collect()
}

/// Parse "jsp:html,tpl:php" into (extension, language) pairs.
fn parse_count_as_list(s: &str) -> Vec<(String, String)> {
    let to_pair = |pair: &str| {
        let (ext, lang) = pair.split_once(':')?;
        Some((ext.trim().to_string(), lang.trim().to_string()))
    };
    s.split(',').filter_map(to_pair).collect()
}

fn parse_format(s: &str) -> OutputFormatType {
    match s {
        "json" => OutputFormatType::Json,
        "csv" => OutputFormatType::Csv,
        "markdown" | "md" => OutputFormatType::Markdown,
        "html" => OutputFormatType::Html,
        "openmetrics" => OutputFormatType::OpenMetrics,
        "badge" => OutputFormatType::Badge,
        "sarif" => OutputFormatType::Sarif,
        _ => OutputFormatType::Console,
    }
}

fn parse_sort(s: &str) -> SortBy {
    match s {
        "files" => SortBy::Files,
        "code" => SortBy::Code,
        "name" => SortBy::Name,
        "size" => SortBy::Size,
        _ => SortBy::Lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn test_load_config_file() {
        let mut file = NamedTempFile::new().unwrap();
        writeln!(
            file,
            r#"
            excludes = "*test*,*mock*"
            lang = "rust,go"
            output = "json"
            threads = 4
            depth = 5
            languages_file = "my-langs.toml"
        "#
        )
        .unwrap();

        let partial = load_config_file(file.path()).unwrap();
        let mut config = Config::default();
        partial.apply_to(&mut config);

        assert_eq!(config.filter.excludes, vec!["*test*", "*mock*"]);
        assert_eq!(config.filter.languages, vec!["rust", "go"]);
        assert_eq!(config.output.format, OutputFormatType::Json);
        assert_eq!(config.walker.threads, 4);
        assert_eq!(config.walker.max_depth, Some(5));
        // Relative languages_file resolves against the config file's dir.
        assert_eq!(
            config.languages_file,
            Some(file.path().parent().unwrap().join("my-langs.toml"))
        );
    }

    #[test]
    fn test_apply_to_leaves_unspecified_fields_untouched() {
        // A config file that only sets `lang` must not reset other fields.
        let partial: PartialConfig = toml::from_str(r#"lang = "rust""#).unwrap();

        let mut config = Config::default();
        config.filter.excludes = vec!["vendor".to_string()];
        config.output.format = OutputFormatType::Html;
        config.walker.threads = 7;

        partial.apply_to(&mut config);

        assert_eq!(config.filter.languages, vec!["rust"]);
        // Untouched by the partial config:
        assert_eq!(config.filter.excludes, vec!["vendor"]);
        assert_eq!(config.output.format, OutputFormatType::Html);
        assert_eq!(config.walker.threads, 7);
    }

    #[test]
    fn zero_depth_from_config_means_unlimited() {
        let partial: PartialConfig = toml::from_str("depth = 0").unwrap();
        let mut config = Config::default();
        config.walker.max_depth = Some(4);

        partial.apply_to(&mut config);

        assert_eq!(config.walker.max_depth, None);
    }

    #[test]
    fn config_rejects_an_inverted_line_range() {
        let mut file = NamedTempFile::new().unwrap();
        writeln!(file, "min_lines = 100\nmax_lines = 10").unwrap();

        let Error::ConfigParse { source, .. } = load_config_file(file.path()).unwrap_err() else {
            panic!("expected config parse error");
        };
        let error = source.to_string();
        assert!(
            error.contains("'min_lines' (100) cannot be greater than 'max_lines' (10)"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn removed_no_op_config_keys_are_rejected() {
        for source in ["git_info = true", "verbose = true", "parallel = false"] {
            let mut file = NamedTempFile::new().unwrap();
            writeln!(file, "{source}").unwrap();
            let Error::ConfigParse { source, .. } = load_config_file(file.path()).unwrap_err()
            else {
                panic!("expected config parse error");
            };
            assert!(source.to_string().contains("no longer supported"));
        }
    }

    #[test]
    fn test_no_dup_scan_from_config_file() {
        // serde silently drops unknown keys, so a missing field would make
        // `no_dup_scan = true` in .codelens.toml a silent no-op.
        let partial: PartialConfig = toml::from_str("no_dup_scan = true").unwrap();

        let mut config = Config::default();
        partial.apply_to(&mut config);
        assert!(config.no_dup_scan);

        // Unspecified leaves the default untouched.
        let partial: PartialConfig = toml::from_str("").unwrap();
        let mut config = Config::default();
        partial.apply_to(&mut config);
        assert!(!config.no_dup_scan);
    }

    #[test]
    fn test_health_model_from_config_file() {
        let partial: PartialConfig = toml::from_str("health_model = \"v1\"").unwrap();
        let mut config = Config::default();
        partial.apply_to(&mut config);
        assert_eq!(config.health_model, HealthModelVersion::V1);

        let config = Config::default();
        assert_eq!(config.health_model, HealthModelVersion::V1);
    }

    #[test]
    fn test_invalid_health_model_lists_supported_values() {
        let mut file = NamedTempFile::new().unwrap();
        writeln!(file, "health_model = \"future\"").unwrap();

        let error = load_config_file(file.path()).unwrap_err();
        let Error::ConfigParse { source, .. } = error else {
            panic!("expected config parse error");
        };
        let detail = source.to_string();
        assert!(detail.contains("v1"));
        assert!(detail.contains("v2"));
    }

    #[test]
    fn test_languages_file_resolves_relative_to_config_dir() {
        // A relative languages_file in .codelens.toml must resolve against
        // the config file's directory, not the process CWD — otherwise the
        // same config breaks when the tool runs from another directory.
        let dir = tempfile::TempDir::new().unwrap();
        let config_path = dir.path().join(".codelens.toml");
        std::fs::write(&config_path, r#"languages_file = "langs.toml""#).unwrap();

        let partial = load_config_file(&config_path).unwrap();
        let mut config = Config::default();
        partial.apply_to(&mut config);

        assert_eq!(config.languages_file, Some(dir.path().join("langs.toml")));
    }

    #[test]
    fn test_languages_file_absolute_path_untouched() {
        let dir = tempfile::TempDir::new().unwrap();
        let config_path = dir.path().join(".codelens.toml");
        // An absolute path must survive as-is (platform-specific: "/abs/..."
        // is NOT absolute on Windows, so build one from the tempdir).
        // TOML literal string (single quotes) keeps Windows backslashes intact.
        let abs_path = dir.path().join("langs.toml");
        std::fs::write(
            &config_path,
            format!("languages_file = '{}'", abs_path.display()),
        )
        .unwrap();

        let partial = load_config_file(&config_path).unwrap();
        let mut config = Config::default();
        partial.apply_to(&mut config);

        assert_eq!(config.languages_file, Some(abs_path));
    }

    #[test]
    fn test_parse_comma_list() {
        assert_eq!(parse_comma_list("a, b, c"), vec!["a", "b", "c"]);
    }

    #[test]
    fn unknown_config_key_is_an_error_with_the_config_path() {
        let mut file = NamedTempFile::new().unwrap();
        writeln!(file, "threds = 4").unwrap();

        let error = load_config_file(file.path()).unwrap_err();

        let Error::ConfigParse { path, source } = error else {
            panic!("expected config parse error");
        };
        assert_eq!(path, file.path());
        assert!(source.to_string().contains("unknown field `threds`"));
    }

    #[test]
    fn invalid_output_and_sort_values_are_errors() {
        for source in [r#"output = "jsno""#, r#"sort = "largest""#] {
            let mut file = NamedTempFile::new().unwrap();
            writeln!(file, "{source}").unwrap();

            assert!(matches!(
                load_config_file(file.path()),
                Err(Error::ConfigParse { .. })
            ));
        }
    }

    #[test]
    fn malformed_count_as_values_are_errors() {
        for value in ["broken", ":rust", "rs:", "rs:rust,"] {
            let mut file = NamedTempFile::new().unwrap();
            writeln!(file, "count_as = \"{value}\"").unwrap();

            assert!(matches!(
                load_config_file(file.path()),
                Err(Error::ConfigParse { .. })
            ));
        }
    }

    #[test]
    fn all_supported_config_enum_values_are_accepted() {
        for (output, expected) in [
            ("console", OutputFormatType::Console),
            ("json", OutputFormatType::Json),
            ("csv", OutputFormatType::Csv),
            ("markdown", OutputFormatType::Markdown),
            ("md", OutputFormatType::Markdown),
            ("html", OutputFormatType::Html),
            ("openmetrics", OutputFormatType::OpenMetrics),
            ("badge", OutputFormatType::Badge),
            ("sarif", OutputFormatType::Sarif),
        ] {
            let mut file = NamedTempFile::new().unwrap();
            writeln!(file, "output = \"{output}\"").unwrap();

            let partial = load_config_file(file.path()).unwrap();
            let mut config = Config::default();
            partial.apply_to(&mut config);
            assert_eq!(config.output.format, expected);
        }

        for (sort, expected) in [
            ("lines", SortBy::Lines),
            ("files", SortBy::Files),
            ("code", SortBy::Code),
            ("name", SortBy::Name),
            ("size", SortBy::Size),
        ] {
            let mut file = NamedTempFile::new().unwrap();
            writeln!(file, "sort = \"{sort}\"").unwrap();

            let partial = load_config_file(file.path()).unwrap();
            let mut config = Config::default();
            partial.apply_to(&mut config);
            assert_eq!(config.output.sort_by, expected);
        }
    }
}
