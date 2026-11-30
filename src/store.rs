//! The index: one SQLite file holding files, passages, the FTS5 full-text
//! index and optional embedding vectors.

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};

use crate::chunk::Passage;
use crate::normalize::fold;

const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS files (
    id         INTEGER PRIMARY KEY,
    path       TEXT NOT NULL UNIQUE,
    kind       TEXT NOT NULL,
    size       INTEGER NOT NULL,
    mtime      INTEGER NOT NULL,
    hash       TEXT NOT NULL,
    indexed_at INTEGER NOT NULL,
    passages   INTEGER NOT NULL,
    error      TEXT
);
CREATE TABLE IF NOT EXISTS passages (
    id         INTEGER PRIMARY KEY,
    file_id    INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    ord        INTEGER NOT NULL,
    text       TEXT NOT NULL,
    heading    TEXT,
    line_start INTEGER,
    line_end   INTEGER,
    page_start INTEGER,
    page_end   INTEGER
);
CREATE INDEX IF NOT EXISTS passages_file ON passages(file_id);
CREATE TABLE IF NOT EXISTS embeddings (
    passage_id INTEGER PRIMARY KEY REFERENCES passages(id) ON DELETE CASCADE,
    model      TEXT NOT NULL,
    dim        INTEGER NOT NULL,
    vec        BLOB NOT NULL
);
CREATE INDEX IF NOT EXISTS embeddings_model ON embeddings(model);
CREATE VIRTUAL TABLE IF NOT EXISTS passages_fts USING fts5(
    body, heading, path,
    content = '',
    contentless_delete = 1,
    tokenize = 'unicode61 remove_diacritics 2'
);
"#;

pub struct Store {
    conn: Connection,
}

/// A file as recorded in the index.
#[derive(Debug, Clone)]
pub struct FileRow {
    pub id: i64,
    pub path: String,
    pub kind: String,
    pub size: i64,
    pub mtime: i64,
    pub hash: String,
    pub passages: i64,
    pub error: Option<String>,
}

/// A stored passage together with the file it came from.
#[derive(Debug, Clone)]
pub struct PassageRow {
    pub id: i64,
    pub path: String,
    pub kind: String,
    pub text: String,
    pub heading: Option<String>,
    pub line_start: Option<u32>,
    pub line_end: Option<u32>,
    pub page_start: Option<u32>,
    pub page_end: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub files: i64,
    pub files_without_text: i64,
    pub passages: i64,
    pub embedded: i64,
    pub last_indexed: Option<i64>,
}

type Result<T> = std::result::Result<T, String>;

fn db_err(e: rusqlite::Error) -> String {
    format!("index database error: {e}")
}

impl Store {
    /// Opens (and if needed creates) the index at `path`.
    pub fn open(path: &Path) -> Result<Store> {
        let conn =
            Connection::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
        Self::init(conn)
    }

    /// Opens an existing index without creating it.
    pub fn open_existing(path: &Path) -> Result<Store> {
        if !path.is_file() {
            return Err(format!("{} does not exist", path.display()));
        }
        Self::open(path)
    }

    #[cfg(test)]
    pub fn in_memory() -> Store {
        Self::init(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn init(conn: Connection) -> Result<Store> {
        conn.busy_timeout(std::time::Duration::from_secs(10))
            .map_err(db_err)?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON; PRAGMA journal_mode = DELETE; PRAGMA synchronous = NORMAL;",
        )
        .map_err(db_err)?;
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(db_err)?;
        if version > SCHEMA_VERSION {
            return Err(format!(
                "the index was written by a newer askdir (schema {version}); rebuild it or upgrade askdir"
            ));
        }
        conn.execute_batch(SCHEMA).map_err(db_err)?;
        conn.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION}"))
            .map_err(db_err)?;
        Ok(Store { conn })
    }

    pub fn begin(&self) -> Result<()> {
        self.conn.execute_batch("BEGIN").map_err(db_err)
    }

    pub fn commit(&self) -> Result<()> {
        self.conn.execute_batch("COMMIT").map_err(db_err)
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        self.conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .map_err(db_err)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO meta(key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map(|_| ())
            .map_err(db_err)
    }

    pub fn files(&self) -> Result<Vec<FileRow>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, path, kind, size, mtime, hash, passages, error FROM files ORDER BY path")
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(FileRow {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    kind: r.get(2)?,
                    size: r.get(3)?,
                    mtime: r.get(4)?,
                    hash: r.get(5)?,
                    passages: r.get(6)?,
                    error: r.get(7)?,
                })
            })
            .map_err(db_err)?;
        rows.collect::<std::result::Result<_, _>>().map_err(db_err)
    }

    /// Records that a file is unchanged apart from its modification time.
    pub fn touch_file(&self, id: i64, mtime: i64) -> Result<()> {
        self.conn
            .execute(
                "UPDATE files SET mtime = ?2 WHERE id = ?1",
                params![id, mtime],
            )
            .map(|_| ())
            .map_err(db_err)
    }

    fn delete_passages_of(&self, file_id: i64) -> Result<()> {
        self.conn
            .execute(
                "DELETE FROM passages_fts WHERE rowid IN (SELECT id FROM passages WHERE file_id = ?1)",
                [file_id],
            )
            .map_err(db_err)?;
        self.conn
            .execute("DELETE FROM passages WHERE file_id = ?1", [file_id])
            .map_err(db_err)?;
        Ok(())
    }

    pub fn delete_file(&self, file_id: i64) -> Result<()> {
        self.delete_passages_of(file_id)?;
        self.conn
            .execute("DELETE FROM files WHERE id = ?1", [file_id])
            .map(|_| ())
            .map_err(db_err)
    }

    /// Removes everything (used by `index --rebuild` and when chunking
    /// settings change).
    pub fn clear(&self) -> Result<()> {
        self.conn
            .execute_batch(
                "DELETE FROM passages_fts; DELETE FROM embeddings; DELETE FROM passages; DELETE FROM files;",
            )
            .map_err(db_err)
    }

    /// Inserts or replaces a file and all its passages.
    #[allow(clippy::too_many_arguments)]
    pub fn put_file(
        &self,
        path: &str,
        kind: &str,
        size: i64,
        mtime: i64,
        hash: &str,
        now: i64,
        passages: &[Passage],
        error: Option<&str>,
    ) -> Result<i64> {
        let existing: Option<i64> = self
            .conn
            .query_row("SELECT id FROM files WHERE path = ?1", [path], |r| r.get(0))
            .optional()
            .map_err(db_err)?;
        let file_id = match existing {
            Some(id) => {
                self.delete_passages_of(id)?;
                self.conn
                    .execute(
                        "UPDATE files SET kind=?2, size=?3, mtime=?4, hash=?5, indexed_at=?6, passages=?7, error=?8 WHERE id=?1",
                        params![id, kind, size, mtime, hash, now, passages.len() as i64, error],
                    )
                    .map_err(db_err)?;
                id
            }
            None => {
                self.conn
                    .execute(
                        "INSERT INTO files(path, kind, size, mtime, hash, indexed_at, passages, error) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                        params![path, kind, size, mtime, hash, now, passages.len() as i64, error],
                    )
                    .map_err(db_err)?;
                self.conn.last_insert_rowid()
            }
        };
        let mut ins = self
            .conn
            .prepare_cached(
                "INSERT INTO passages(file_id, ord, text, heading, line_start, line_end, page_start, page_end) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            )
            .map_err(db_err)?;
        let mut fts = self
            .conn
            .prepare_cached(
                "INSERT INTO passages_fts(rowid, body, heading, path) VALUES (?1,?2,?3,?4)",
            )
            .map_err(db_err)?;
        let folded_path = fold(&path.replace(['/', '\\', '_', '-', '.'], " "));
        for (ord, p) in passages.iter().enumerate() {
            ins.execute(params![
                file_id,
                ord as i64,
                p.text,
                p.heading,
                p.line_start,
                p.line_end,
                p.page_start,
                p.page_end
            ])
            .map_err(db_err)?;
            let id = self.conn.last_insert_rowid();
            fts.execute(params![
                id,
                fold(&p.text),
                p.heading.as_deref().map(fold).unwrap_or_default(),
                folded_path
            ])
            .map_err(db_err)?;
        }
        Ok(file_id)
    }

    /// Full-text search. Returns passage ids with their BM25 score (lower is
    /// better, as SQLite reports it), best first.
    pub fn search_fts(&self, match_expr: &str, limit: usize) -> Result<Vec<(i64, f64)>> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT rowid, bm25(passages_fts, 1.0, 2.0, 1.0) AS score FROM passages_fts
                 WHERE passages_fts MATCH ?1 ORDER BY score LIMIT ?2",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![match_expr, limit as i64], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(db_err)?;
        rows.collect::<std::result::Result<_, _>>().map_err(db_err)
    }

    pub fn passage(&self, id: i64) -> Result<Option<PassageRow>> {
        self.conn
            .query_row(
                "SELECT p.id, f.path, f.kind, p.text, p.heading, p.line_start, p.line_end, p.page_start, p.page_end
                 FROM passages p JOIN files f ON f.id = p.file_id WHERE p.id = ?1",
                [id],
                |r| {
                    Ok(PassageRow {
                        id: r.get(0)?,
                        path: r.get(1)?,
                        kind: r.get(2)?,
                        text: r.get(3)?,
                        heading: r.get(4)?,
                        line_start: r.get(5)?,
                        line_end: r.get(6)?,
                        page_start: r.get(7)?,
                        page_end: r.get(8)?,
                    })
                },
            )
            .optional()
            .map_err(db_err)
    }

    /// Passages that have no vector for `model` yet, up to `limit`.
    pub fn missing_embeddings(&self, model: &str, limit: usize) -> Result<Vec<PassageRow>> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT p.id FROM passages p LEFT JOIN embeddings e ON e.passage_id = p.id AND e.model = ?1
                 WHERE e.passage_id IS NULL ORDER BY p.id LIMIT ?2",
            )
            .map_err(db_err)?;
        let ids: Vec<i64> = stmt
            .query_map(params![model, limit as i64], |r| r.get(0))
            .map_err(db_err)?
            .collect::<std::result::Result<_, _>>()
            .map_err(db_err)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(p) = self.passage(id)? {
                out.push(p);
            }
        }
        Ok(out)
    }

    pub fn count_missing_embeddings(&self, model: &str) -> Result<i64> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM passages p LEFT JOIN embeddings e ON e.passage_id = p.id AND e.model = ?1
                 WHERE e.passage_id IS NULL",
                [model],
                |r| r.get(0),
            )
            .map_err(db_err)
    }

    pub fn put_embedding(&self, passage_id: i64, model: &str, vec: &[f32]) -> Result<()> {
        let mut blob = Vec::with_capacity(vec.len() * 4);
        for v in vec {
            blob.extend_from_slice(&v.to_le_bytes());
        }
        self.conn
            .execute(
                "INSERT OR REPLACE INTO embeddings(passage_id, model, dim, vec) VALUES (?1,?2,?3,?4)",
                params![passage_id, model, vec.len() as i64, blob],
            )
            .map(|_| ())
            .map_err(db_err)
    }

    /// Calls `f` for every stored vector of `model`.
    pub fn for_each_embedding(&self, model: &str, mut f: impl FnMut(i64, &[f32])) -> Result<()> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT passage_id, vec FROM embeddings WHERE model = ?1")
            .map_err(db_err)?;
        let mut rows = stmt.query([model]).map_err(db_err)?;
        let mut buf: Vec<f32> = Vec::new();
        while let Some(row) = rows.next().map_err(db_err)? {
            let id: i64 = row.get(0).map_err(db_err)?;
            let blob = row
                .get_ref(1)
                .map_err(db_err)?
                .as_blob()
                .map_err(|e| e.to_string())?;
            buf.clear();
            buf.extend(
                blob.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| f32::from_le_bytes(*c)),
            );
            f(id, &buf);
        }
        Ok(())
    }

    /// Models that have vectors in the index, with counts.
    pub fn embedding_models(&self) -> Result<Vec<(String, i64)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT model, COUNT(*) FROM embeddings GROUP BY model ORDER BY model")
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(db_err)?;
        rows.collect::<std::result::Result<_, _>>().map_err(db_err)
    }

    pub fn stats(&self, model: Option<&str>) -> Result<Stats> {
        let q = |sql: &str| -> Result<i64> {
            self.conn.query_row(sql, [], |r| r.get(0)).map_err(db_err)
        };
        let embedded = match model {
            Some(m) => self
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM embeddings WHERE model = ?1",
                    [m],
                    |r| r.get(0),
                )
                .map_err(db_err)?,
            None => 0,
        };
        Ok(Stats {
            files: q("SELECT COUNT(*) FROM files")?,
            files_without_text: q("SELECT COUNT(*) FROM files WHERE passages = 0")?,
            passages: q("SELECT COUNT(*) FROM passages")?,
            embedded,
            last_indexed: self
                .conn
                .query_row("SELECT MAX(indexed_at) FROM files", [], |r| r.get(0))
                .map_err(db_err)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passage(text: &str) -> Passage {
        Passage {
            text: text.into(),
            heading: Some("Başlık".into()),
            line_start: Some(1),
            line_end: Some(2),
            page_start: None,
            page_end: None,
        }
    }

    #[test]
    fn replacing_a_file_replaces_its_fts_rows() {
        let s = Store::in_memory();
        s.put_file(
            "a.txt",
            "text",
            1,
            1,
            "h",
            0,
            &[passage("old words here")],
            None,
        )
        .unwrap();
        assert_eq!(s.search_fts("\"old\"", 10).unwrap().len(), 1);
        s.put_file(
            "a.txt",
            "text",
            2,
            2,
            "h2",
            0,
            &[passage("new content")],
            None,
        )
        .unwrap();
        assert!(s.search_fts("\"old\"", 10).unwrap().is_empty());
        assert_eq!(s.search_fts("\"new\"", 10).unwrap().len(), 1);
        // Heading is folded and searchable too.
        assert_eq!(s.search_fts("\"baslik\"", 10).unwrap().len(), 1);
        let id = s.files().unwrap()[0].id;
        s.delete_file(id).unwrap();
        assert!(s.search_fts("\"new\"", 10).unwrap().is_empty());
        assert_eq!(s.stats(None).unwrap().passages, 0);
    }

    #[test]
    fn embeddings_round_trip_and_cascade() {
        let s = Store::in_memory();
        s.put_file(
            "a.txt",
            "text",
            1,
            1,
            "h",
            0,
            &[passage("x"), passage("y")],
            None,
        )
        .unwrap();
        let missing = s.missing_embeddings("m", 10).unwrap();
        assert_eq!(missing.len(), 2);
        s.put_embedding(missing[0].id, "m", &[0.5, -1.25]).unwrap();
        assert_eq!(s.count_missing_embeddings("m").unwrap(), 1);
        let mut seen = Vec::new();
        s.for_each_embedding("m", |id, v| seen.push((id, v.to_vec())))
            .unwrap();
        assert_eq!(seen, vec![(missing[0].id, vec![0.5, -1.25])]);
        s.put_file("a.txt", "text", 2, 2, "h2", 0, &[passage("z")], None)
            .unwrap();
        assert!(s.embedding_models().unwrap().is_empty());
    }
}
