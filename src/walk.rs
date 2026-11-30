//! Finds the files to index, honouring `.gitignore`, `.ignore`,
//! `.askdirignore`, the `exclude` patterns from the config and a size limit.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::config::{IndexConfig, CONFIG_FILE, IGNORE_FILE, INDEX_FILE};
use crate::extract::{kind_for, Kind};

#[derive(Debug, Clone)]
pub struct Entry {
    /// Path relative to the root, with `/` separators.
    pub rel: String,
    pub abs: PathBuf,
    pub size: u64,
    /// Modification time in nanoseconds since the Unix epoch.
    pub mtime: i64,
    pub kind: Kind,
}

#[derive(Debug, Default)]
pub struct Walk {
    pub entries: Vec<Entry>,
    /// Supported files skipped because they exceed the size limit.
    pub too_large: Vec<(String, u64)>,
    /// Files with an extension askdir does not read.
    pub unsupported: usize,
    /// Directories or files that could not be read.
    pub errors: Vec<String>,
}

pub fn mtime_ns(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0)
}

/// Turns a path below `root` into the form stored in the index.
pub fn rel_path(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Walks `root`. `skip` lists extra absolute paths to leave out (the index
/// file when it lives elsewhere, an explicit config file).
pub fn walk(root: &Path, cfg: &IndexConfig, skip: &[PathBuf]) -> Walk {
    let mut out = Walk::default();
    let mut builder = ignore::WalkBuilder::new(root);
    builder
        .hidden(!cfg.include_hidden)
        .follow_links(cfg.follow_symlinks)
        .git_ignore(true)
        .git_exclude(false)
        .git_global(false)
        .ignore(true)
        .parents(false)
        .require_git(false)
        .add_custom_ignore_filename(IGNORE_FILE)
        .sort_by_file_name(|a, b| a.cmp(b));
    if !cfg.exclude.is_empty() {
        let mut ob = ignore::overrides::OverrideBuilder::new(root);
        for pat in &cfg.exclude {
            if let Err(e) = ob.add(&format!("!{pat}")) {
                out.errors.push(format!("exclude pattern {pat:?}: {e}"));
            }
        }
        match ob.build() {
            Ok(o) => {
                builder.overrides(o);
            }
            Err(e) => out.errors.push(format!("exclude patterns: {e}")),
        }
    }
    let max = cfg.max_file_bytes();
    for result in builder.build() {
        let dent = match result {
            Ok(d) => d,
            Err(e) => {
                out.errors.push(e.to_string());
                continue;
            }
        };
        if !dent.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let path = dent.path();
        if dent.depth() == 1 {
            let name = dent.file_name().to_string_lossy();
            if name == INDEX_FILE
                || name.starts_with(&format!("{INDEX_FILE}-"))
                || name == CONFIG_FILE
                || name == IGNORE_FILE
            {
                continue;
            }
        }
        if skip.iter().any(|s| s == path) {
            continue;
        }
        let Some(kind) = kind_for(path) else {
            out.unsupported += 1;
            continue;
        };
        let meta = match dent.metadata() {
            Ok(m) => m,
            Err(e) => {
                out.errors.push(format!("{}: {e}", path.display()));
                continue;
            }
        };
        let rel = rel_path(root, path);
        if meta.len() > max {
            out.too_large.push((rel, meta.len()));
            continue;
        }
        out.entries.push(Entry {
            rel,
            abs: path.to_path_buf(),
            size: meta.len(),
            mtime: mtime_ns(&meta),
            kind,
        });
    }
    out
}
