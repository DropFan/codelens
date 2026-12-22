//! File-system state tracking for reusable MCP analysis results.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use anyhow::Context;
use codelens_core::filter::{Filter, FilterChain};
use codelens_core::{analyze, Config};

#[derive(Debug, Clone, PartialEq, Eq)]
struct WorkspaceEntryState {
    path: PathBuf,
    kind: u8,
    len: u64,
    modified: Option<SystemTime>,
}

impl WorkspaceEntryState {
    fn new(path: PathBuf, metadata: &fs::Metadata) -> Self {
        Self {
            path,
            kind: if metadata.is_dir() {
                0
            } else if metadata.is_file() {
                1
            } else {
                2
            },
            len: metadata.len(),
            modified: metadata.modified().ok(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WorkspaceState {
    entries: Vec<WorkspaceEntryState>,
}

impl WorkspaceState {
    fn capture(root: &Path, config: &Config) -> std::io::Result<Self> {
        let filter = FilterChain::new(config).map_err(std::io::Error::other)?;
        let mut entries = Vec::new();
        let mut pending = vec![root.to_path_buf()];

        while let Some(path) = pending.pop() {
            let metadata = fs::symlink_metadata(&path)?;
            entries.push(WorkspaceEntryState::new(path.clone(), &metadata));

            if !metadata.is_dir() {
                continue;
            }

            let mut children = fs::read_dir(&path)?.collect::<std::io::Result<Vec<_>>>()?;
            children.sort_by_key(|entry| entry.path());
            for child in children.into_iter().rev() {
                let child_path = child.path();
                let child_type = child.file_type()?;
                if child_type.is_dir() && !filter.should_include(&child_path, true) {
                    continue;
                }
                pending.push(child_path);
            }
        }

        // The walker can inherit rules outside a subdirectory scan. Check
        // missing paths again on each capture so newly created rules count.
        let mut track = |path: PathBuf| -> std::io::Result<()> {
            match fs::metadata(&path) {
                Ok(metadata) => entries.push(WorkspaceEntryState::new(path, &metadata)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            Ok(())
        };
        if let Some(path) = &config.languages_file {
            track(path.clone())?;
        }
        if root.is_file() && !config.filter.no_linguist {
            track(root.with_file_name(".gitattributes"))?;
        }
        for parent in root.ancestors().skip(1) {
            track(parent.join(".ignore"))?;
            track(parent.join(".codelensignore"))?;
            for name in &config.walker.custom_ignores {
                track(parent.join(name))?;
            }
            if config.walker.use_gitignore {
                track(parent.join(".gitignore"))?;
            }
        }
        if config.walker.use_gitignore {
            for dir in root.ancestors().filter(|dir| dir.join(".git").is_dir()) {
                track(dir.join(".git/info/exclude"))?;
            }
        }
        entries.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(Self { entries })
    }
}

struct CachedAnalysis {
    state: WorkspaceState,
    result: Arc<codelens_core::AnalysisResult>,
}

#[derive(Default)]
pub(super) struct AnalysisCache {
    entries: HashMap<PathBuf, CachedAnalysis>,
}

impl AnalysisCache {
    const MAX_ENTRIES: usize = 8;

    pub(super) fn analysis(
        &mut self,
        path: &Path,
        config: &Config,
    ) -> anyhow::Result<Arc<codelens_core::AnalysisResult>> {
        // Only the state walk needs an absolute root. The analyzer uses the
        // requested path for test detection and for paths in the report.
        let root = fs::canonicalize(path)
            .with_context(|| format!("analysis path does not exist: {}", path.display()))?;
        let before = WorkspaceState::capture(&root, config).ok();

        if let (Some(state), Some(cached)) = (before.as_ref(), self.entries.get(path)) {
            if &cached.state == state {
                return Ok(Arc::clone(&cached.result));
            }
        }
        self.entries.remove(path);

        let result = Arc::new(analyze(&[path], config)?);
        let after = WorkspaceState::capture(&root, config).ok();
        if let (Some(before), Some(after)) = (before, after) {
            if before == after {
                if self.entries.len() >= Self::MAX_ENTRIES {
                    if let Some(oldest) = self.entries.keys().next().cloned() {
                        self.entries.remove(&oldest);
                    }
                }
                self.entries.insert(
                    path.to_path_buf(),
                    CachedAnalysis {
                        state: after,
                        result: Arc::clone(&result),
                    },
                );
            }
        }
        Ok(result)
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_absolute_scan_does_not_change_relative_paths() {
        let relative = Path::new("src/main.rs");
        let absolute = fs::canonicalize(relative).unwrap();
        let mut cache = AnalysisCache::default();
        let config = Config::default();
        cache.analysis(&absolute, &config).unwrap();
        let result = cache.analysis(relative, &config).unwrap();
        assert_eq!(result.files[0].path, relative);
    }

    #[test]
    fn parent_ignore_changes_invalidate_subdirectory_scans() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        fs::create_dir(&src).unwrap();
        fs::create_dir(dir.path().join(".git")).unwrap();
        fs::write(src.join("lib.rs"), "pub fn example() {}\n").unwrap();
        let mut cache = AnalysisCache::default();
        let config = Config::default();
        let mut count = || cache.analysis(&src, &config).unwrap().summary.total_files;
        assert_eq!(count(), 1);
        let rules = dir.path().join(".gitignore");
        fs::write(&rules, "src/lib.rs\n").unwrap();
        assert_eq!(count(), 0);
        fs::write(&rules, "").unwrap();
        assert_eq!(count(), 1);
    }

    #[test]
    fn external_language_changes_invalidate_cached_results() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("example.myl");
        let languages = dir.path().join("languages.toml");
        fs::write(&file, "hello\n").unwrap();
        let config = Config {
            languages_file: Some(languages.clone()),
            ..Config::default()
        };
        let mut cache = AnalysisCache::default();
        for name in ["MyLang", "Renamed"] {
            fs::write(
                &languages,
                format!("[mylang]\nname = '{name}'\nextensions = ['.myl']\n"),
            )
            .unwrap();
            let result = cache.analysis(&file, &config).unwrap();
            assert_eq!(result.files[0].language, name);
        }
    }
}
