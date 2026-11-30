//! Incremental indexing: walk, extract, chunk, store, then embed what is
//! missing.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::chunk::chunk;
use crate::config::Config;
use crate::extract::extract;
use crate::llm::{Embedder, LlmError};
use crate::store::Store;
use crate::walk::{walk, Entry};

/// What one indexing run did.
#[derive(Debug, Default, Clone)]
pub struct Report {
    pub new: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub removed: usize,
    /// Files that were read but gave no text (e.g. scanned PDFs).
    pub no_text: Vec<String>,
    /// Files that could not be read, with the reason.
    pub failed: Vec<(String, String)>,
    pub too_large: Vec<(String, u64)>,
    pub unsupported: usize,
    pub walk_errors: Vec<String>,
    pub passages_added: usize,
    pub embedded: usize,
    pub embed_error: Option<LlmError>,
    pub rebuilt: bool,
    pub elapsed_ms: u128,
}

pub struct Options<'a> {
    pub rebuild: bool,
    pub embed: bool,
    pub allow_remote: bool,
    /// Extra absolute paths to leave out of the walk.
    pub skip: Vec<PathBuf>,
    /// Called with (done, total) while files are processed.
    pub progress: Option<&'a mut dyn FnMut(usize, usize)>,
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn hash_bytes(bytes: &[u8]) -> String {
    format!("{:016x}", xxhash_rust::xxh3::xxh3_64(bytes))
}

/// The chunking settings are stored so that changing them triggers a full
/// rebuild instead of mixing passages of two shapes.
fn chunk_signature(cfg: &Config) -> String {
    format!("v1:{}:{}", cfg.index.chunk_chars, cfg.index.overlap_chars)
}

/// Indexes `root` into `store`.
pub fn run(store: &Store, root: &Path, cfg: &Config, mut opts: Options) -> Result<Report, String> {
    let started = Instant::now();
    let mut report = Report::default();
    let signature = chunk_signature(cfg);
    if opts.rebuild || store.meta("chunking")?.is_some_and(|s| s != signature) {
        store.clear()?;
        report.rebuilt = true;
    }
    store.set_meta("chunking", &signature)?;

    let walked = walk(root, &cfg.index, &opts.skip);
    report.too_large = walked.too_large;
    report.unsupported = walked.unsupported;
    report.walk_errors = walked.errors;

    let known: HashMap<String, crate::store::FileRow> = store
        .files()?
        .into_iter()
        .map(|f| (f.path.clone(), f))
        .collect();
    let seen: HashSet<&str> = walked.entries.iter().map(|e| e.rel.as_str()).collect();
    let chunk_opts = cfg.index.chunk_options();
    let now = now_secs();
    let total = walked.entries.len();

    store.begin()?;
    let mut pending = 0usize;
    for (i, entry) in walked.entries.iter().enumerate() {
        if let Some(cb) = opts.progress.as_mut() {
            cb(i, total);
        }
        let prev = known.get(&entry.rel);
        if let Some(p) = prev {
            if p.size == entry.size as i64
                && p.mtime == entry.mtime
                && p.kind == entry.kind.as_str()
            {
                report.unchanged += 1;
                if p.passages == 0 {
                    note_empty(&mut report, &entry.rel, p.error.as_deref());
                }
                continue;
            }
        }
        let bytes = match std::fs::read(&entry.abs) {
            Ok(b) => b,
            Err(e) => {
                report.failed.push((entry.rel.clone(), e.to_string()));
                continue;
            }
        };
        let hash = hash_bytes(&bytes);
        if let Some(p) = prev {
            if p.hash == hash && p.kind == entry.kind.as_str() {
                store.touch_file(p.id, entry.mtime)?;
                report.unchanged += 1;
                if p.passages == 0 {
                    note_empty(&mut report, &entry.rel, p.error.as_deref());
                }
                continue;
            }
        }
        let n = index_one(store, entry, &bytes, &hash, now, chunk_opts, &mut report)?;
        report.passages_added += n;
        if prev.is_some() {
            report.changed += 1;
        } else {
            report.new += 1;
        }
        pending += 1;
        if pending >= 64 {
            store.commit()?;
            store.begin()?;
            pending = 0;
        }
    }
    for (path, row) in &known {
        if !seen.contains(path.as_str()) && !report.rebuilt {
            store.delete_file(row.id)?;
            report.removed += 1;
        }
    }
    store.set_meta("last_index", &now.to_string())?;
    store.commit()?;
    if let Some(cb) = opts.progress.as_mut() {
        cb(total, total);
    }

    if opts.embed {
        if let Some(ecfg) = &cfg.embeddings {
            match Embedder::new(ecfg, opts.allow_remote) {
                Ok(embedder) => {
                    let (done, err) = embed_missing(store, &embedder)?;
                    report.embedded = done;
                    report.embed_error = err;
                }
                Err(e) => report.embed_error = Some(e),
            }
        }
    }
    report.elapsed_ms = started.elapsed().as_millis();
    Ok(report)
}

fn note_empty(report: &mut Report, rel: &str, error: Option<&str>) {
    match error {
        Some(e) => report.failed.push((rel.to_string(), e.to_string())),
        None => report.no_text.push(rel.to_string()),
    }
}

fn index_one(
    store: &Store,
    entry: &Entry,
    bytes: &[u8],
    hash: &str,
    now: i64,
    chunk_opts: crate::chunk::ChunkOptions,
    report: &mut Report,
) -> Result<usize, String> {
    let kind = entry.kind.as_str();
    match extract(entry.kind, bytes, &entry.abs) {
        Ok(blocks) => {
            let passages = chunk(&blocks, chunk_opts);
            if passages.is_empty() {
                report.no_text.push(entry.rel.clone());
            }
            store.put_file(
                &entry.rel,
                kind,
                entry.size as i64,
                entry.mtime,
                hash,
                now,
                &passages,
                None,
            )?;
            Ok(passages.len())
        }
        Err(e) => {
            // Recorded with the error so it is not retried until it changes.
            store.put_file(
                &entry.rel,
                kind,
                entry.size as i64,
                entry.mtime,
                hash,
                now,
                &[],
                Some(&e),
            )?;
            report.failed.push((entry.rel.clone(), e));
            Ok(0)
        }
    }
}

/// Text sent to the embedding model for a passage.
pub fn embedding_input(path: &str, heading: Option<&str>, text: &str) -> String {
    let mut s = String::new();
    s.push_str(path);
    if let Some(h) = heading {
        s.push_str(" - ");
        s.push_str(h);
    }
    s.push('\n');
    s.extend(text.chars().take(2000));
    s
}

/// Computes vectors for every passage that has none for the embedder's
/// model. Stops at the first endpoint error and returns it; what was done
/// so far is kept.
pub fn embed_missing(
    store: &Store,
    embedder: &Embedder,
) -> Result<(usize, Option<LlmError>), String> {
    let mut done = 0usize;
    loop {
        let batch = store.missing_embeddings(embedder.model(), embedder.batch_size())?;
        if batch.is_empty() {
            return Ok((done, None));
        }
        let inputs: Vec<String> = batch
            .iter()
            .map(|p| embedding_input(&p.path, p.heading.as_deref(), &p.text))
            .collect();
        let vectors = match embedder.embed(&inputs) {
            Ok(v) => v,
            Err(e) => return Ok((done, Some(e))),
        };
        store.begin()?;
        for (p, v) in batch.iter().zip(&vectors) {
            store.put_embedding(p.id, embedder.model(), v)?;
        }
        store.commit()?;
        done += batch.len();
    }
}

/// Counts files that changed since the last run, without hashing:
/// (new, modified, deleted).
pub fn stale(
    store: &Store,
    root: &Path,
    cfg: &Config,
    skip: &[PathBuf],
) -> Result<(usize, usize, usize), String> {
    let walked = walk(root, &cfg.index, skip);
    let known: HashMap<String, (i64, i64)> = store
        .files()?
        .into_iter()
        .map(|f| (f.path, (f.size, f.mtime)))
        .collect();
    let mut new = 0;
    let mut modified = 0;
    let mut seen = HashSet::new();
    for e in &walked.entries {
        seen.insert(e.rel.as_str());
        match known.get(&e.rel) {
            None => new += 1,
            Some(&(size, mtime)) if size != e.size as i64 || mtime != e.mtime => modified += 1,
            _ => {}
        }
    }
    let deleted = known.keys().filter(|k| !seen.contains(k.as_str())).count();
    Ok((new, modified, deleted))
}
