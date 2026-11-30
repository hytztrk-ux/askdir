//! Incremental indexing, ignore rules and limits, through the library.

mod common;

use std::path::Path;
use std::time::{Duration, SystemTime};

use askdir::config::Config;
use askdir::indexer::{self, Options, Report};
use askdir::search;
use askdir::store::Store;
use common::write;

fn run(store: &Store, root: &Path, cfg: &Config) -> Report {
    indexer::run(
        store,
        root,
        cfg,
        Options {
            rebuild: false,
            embed: true,
            allow_remote: false,
            skip: vec![root.join(askdir::config::INDEX_FILE)],
            progress: None,
        },
    )
    .unwrap()
}

fn set_mtime(path: &Path, secs_ago: u64) {
    let f = std::fs::File::options().write(true).open(path).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(secs_ago))
        .unwrap();
}

fn paths(store: &Store, query: &str) -> Vec<String> {
    search::search(store, query, 10, None, 0.0)
        .unwrap()
        .hits
        .into_iter()
        .map(|h| h.passage.path)
        .collect()
}

#[test]
fn reindex_skips_unchanged_updates_changed_and_removes_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "a.txt", "alpha apples");
    write(root, "b.md", "# B\n\nbravo bananas");
    write(root, "sub/c.txt", "charlie cherries");
    let store = Store::open(&root.join(".askdir.db")).unwrap();
    let cfg = Config::default();

    let r = run(&store, root, &cfg);
    assert_eq!((r.new, r.changed, r.unchanged, r.removed), (3, 0, 0, 0));
    assert_eq!(r.passages_added, 3);

    let r = run(&store, root, &cfg);
    assert_eq!((r.new, r.changed, r.unchanged, r.removed), (0, 0, 3, 0));
    assert_eq!(r.passages_added, 0);

    // Same content, new modification time: hashed, recognised as unchanged.
    set_mtime(&root.join("a.txt"), 3600);
    let r = run(&store, root, &cfg);
    assert_eq!((r.new, r.changed, r.unchanged), (0, 0, 3));
    // ...and the new mtime was stored, so the next run does not hash again.
    let row = store
        .files()
        .unwrap()
        .into_iter()
        .find(|f| f.path == "a.txt")
        .unwrap();
    let meta = std::fs::metadata(root.join("a.txt")).unwrap();
    assert_eq!(row.mtime, askdir::walk::mtime_ns(&meta));

    // Changed content.
    write(root, "a.txt", "alpha avocados");
    set_mtime(&root.join("a.txt"), 10);
    let r = run(&store, root, &cfg);
    assert_eq!((r.new, r.changed, r.unchanged), (0, 1, 2));
    assert!(paths(&store, "apples").is_empty());
    assert_eq!(paths(&store, "avocados"), ["a.txt"]);

    // Deleted and added.
    std::fs::remove_file(root.join("sub/c.txt")).unwrap();
    write(root, "d.txt", "delta dates");
    let r = run(&store, root, &cfg);
    assert_eq!((r.new, r.changed, r.unchanged, r.removed), (1, 0, 2, 1));
    assert!(paths(&store, "cherries").is_empty());
    assert_eq!(paths(&store, "dates"), ["d.txt"]);
    assert_eq!(store.stats(None).unwrap().files, 3);
}

#[test]
fn changing_chunk_settings_rebuilds() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "a.txt", "word ".repeat(600));
    let store = Store::open(&root.join(".askdir.db")).unwrap();
    let mut cfg = Config::default();
    let r = run(&store, root, &cfg);
    assert!(!r.rebuilt);
    let before = store.stats(None).unwrap().passages;
    cfg.index.chunk_chars = 400;
    cfg.index.overlap_chars = 0;
    let r = run(&store, root, &cfg);
    assert!(r.rebuilt);
    assert_eq!(r.new, 1);
    assert!(store.stats(None).unwrap().passages > before);
}

#[test]
fn ignore_files_patterns_hidden_files_and_size_limit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".gitignore", "build/\n*.log\n");
    write(root, ".askdirignore", "private.md\n");
    write(root, "sub/.askdirignore", "draft-*.txt\n");
    write(root, "keep.md", "kept keepsake");
    write(root, "build/out.txt", "build artefact");
    write(root, "debug.log", "log line");
    write(root, "private.md", "secret diary");
    write(root, "sub/draft-1.txt", "draft text");
    write(root, "sub/final.txt", "final text");
    write(root, ".hidden/notes.txt", "hidden notes");
    write(root, "vendor/lib.js", "vendored code");
    write(root, "big.txt", "x".repeat(300 * 1024));
    write(root, "askdir.toml", "[search]\nlimit = 5\n");

    let store = Store::open(&root.join(".askdir.db")).unwrap();
    let mut cfg = Config::default();
    cfg.index.exclude = vec!["vendor/".into()];
    cfg.index.max_file_mb = 0.25;
    let r = run(&store, root, &cfg);
    let files: Vec<String> = store.files().unwrap().into_iter().map(|f| f.path).collect();
    assert_eq!(files, ["keep.md", "sub/final.txt"]);
    assert_eq!(r.too_large.len(), 1);
    assert_eq!(r.too_large[0].0, "big.txt");

    // Hidden files can be included on request.
    cfg.index.include_hidden = true;
    run(&store, root, &cfg);
    let files: Vec<String> = store.files().unwrap().into_iter().map(|f| f.path).collect();
    assert!(
        files.contains(&".hidden/notes.txt".to_string()),
        "{files:?}"
    );
    assert!(!files.iter().any(|f| f.contains("askdir")), "{files:?}");
}

#[test]
fn unreadable_and_textless_files_are_reported_once_and_kept_out_of_search() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "scan.pdf", common::make_textless_pdf());
    write(root, "broken.docx", "this is not a zip file");
    write(root, "ok.txt", "fine");
    let store = Store::open(&root.join(".askdir.db")).unwrap();
    let cfg = Config::default();
    let r = run(&store, root, &cfg);
    assert_eq!(r.no_text, ["scan.pdf"]);
    assert_eq!(r.failed.len(), 1);
    assert_eq!(r.failed[0].0, "broken.docx");
    assert!(r.failed[0].1.contains("DOCX"), "{:?}", r.failed);
    // Not retried while unchanged, but still listed.
    let r = run(&store, root, &cfg);
    assert_eq!(r.unchanged, 3);
    assert_eq!(r.no_text, ["scan.pdf"]);
    assert_eq!(r.failed.len(), 1);
    let stats = store.stats(None).unwrap();
    assert_eq!(
        (stats.files, stats.files_without_text, stats.passages),
        (3, 2, 1)
    );
}

#[test]
fn stale_counts_without_reindexing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "a.txt", "one");
    write(root, "b.txt", "two");
    let store = Store::open(&root.join(".askdir.db")).unwrap();
    let cfg = Config::default();
    run(&store, root, &cfg);
    let skip = vec![root.join(".askdir.db")];
    assert_eq!(
        indexer::stale(&store, root, &cfg, &skip).unwrap(),
        (0, 0, 0)
    );
    write(root, "a.txt", "one changed");
    set_mtime(&root.join("a.txt"), 5);
    std::fs::remove_file(root.join("b.txt")).unwrap();
    write(root, "c.txt", "three");
    assert_eq!(
        indexer::stale(&store, root, &cfg, &skip).unwrap(),
        (1, 1, 1)
    );
}
