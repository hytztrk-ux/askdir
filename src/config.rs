//! Configuration: `askdir.toml` in the indexed folder, or a global file.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::chunk::ChunkOptions;

/// Name of the index file, created in the root of the indexed folder.
pub const INDEX_FILE: &str = ".askdir.db";
/// Name of the per-folder configuration file.
pub const CONFIG_FILE: &str = "askdir.toml";
/// Extra ignore file (gitignore syntax) read in every directory.
pub const IGNORE_FILE: &str = ".askdirignore";

/// The commented configuration written by `askdir init`.
pub const EXAMPLE_CONFIG: &str = include_str!("../askdir.example.toml");

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    /// "en", "tr" or "auto".
    pub language: Option<String>,
    pub index: IndexConfig,
    pub search: SearchConfig,
    pub embeddings: Option<EmbeddingsConfig>,
    pub chat: Option<ChatConfig>,
    pub network: NetworkConfig,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct IndexConfig {
    /// Files larger than this (in MiB) are skipped.
    pub max_file_mb: f64,
    pub include_hidden: bool,
    pub follow_symlinks: bool,
    /// Extra gitignore-style patterns to leave out.
    pub exclude: Vec<String>,
    pub chunk_chars: usize,
    pub overlap_chars: usize,
}

impl Default for IndexConfig {
    fn default() -> Self {
        let c = ChunkOptions::default();
        IndexConfig {
            max_file_mb: 25.0,
            include_hidden: false,
            follow_symlinks: false,
            exclude: Vec::new(),
            chunk_chars: c.max_chars,
            overlap_chars: c.overlap_chars,
        }
    }
}

impl IndexConfig {
    pub fn chunk_options(&self) -> ChunkOptions {
        ChunkOptions {
            max_chars: self.chunk_chars,
            overlap_chars: self.overlap_chars,
        }
    }

    pub fn max_file_bytes(&self) -> u64 {
        (self.max_file_mb.max(0.0) * 1024.0 * 1024.0) as u64
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SearchConfig {
    pub limit: usize,
    /// Vector hits below this cosine similarity are ignored.
    pub min_similarity: f32,
}

impl Default for SearchConfig {
    fn default() -> Self {
        SearchConfig {
            limit: 10,
            min_similarity: 0.3,
        }
    }
}

/// Which HTTP API a local server speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Api {
    /// Ollama's native API (`/api/embed`, `/api/chat`).
    Ollama,
    /// OpenAI-compatible API (`/embeddings`, `/chat/completions`), as served
    /// by llama.cpp's server, LM Studio, vLLM, LocalAI and Ollama's `/v1`.
    Openai,
}

impl Api {
    pub fn as_str(self) -> &'static str {
        match self {
            Api::Ollama => "ollama",
            Api::Openai => "openai",
        }
    }
}

fn default_api() -> Api {
    Api::Ollama
}
fn default_url() -> String {
    "http://127.0.0.1:11434".into()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmbeddingsConfig {
    #[serde(default = "default_api")]
    pub api: Api,
    #[serde(default = "default_url")]
    pub url: String,
    pub model: String,
    /// Name of an environment variable holding an API key, if the server
    /// wants one.
    #[serde(default)]
    pub api_key_env: Option<String>,
    #[serde(default = "default_batch")]
    pub batch_size: usize,
    #[serde(default = "default_embed_timeout")]
    pub timeout_secs: u64,
}

fn default_batch() -> usize {
    16
}
fn default_embed_timeout() -> u64 {
    120
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatConfig {
    #[serde(default = "default_api")]
    pub api: Api,
    #[serde(default = "default_url")]
    pub url: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub api_key_env: Option<String>,
    /// How many passages are sent with each question.
    #[serde(default = "default_passages")]
    pub passages: usize,
    #[serde(default = "default_temperature")]
    pub temperature: f32,
    #[serde(default = "default_chat_timeout")]
    pub timeout_secs: u64,
}

fn default_passages() -> usize {
    6
}
fn default_temperature() -> f32 {
    0.1
}
fn default_chat_timeout() -> u64 {
    300
}

impl Default for ChatConfig {
    fn default() -> Self {
        ChatConfig {
            api: default_api(),
            url: default_url(),
            model: String::new(),
            api_key_env: None,
            passages: default_passages(),
            temperature: default_temperature(),
            timeout_secs: default_chat_timeout(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct NetworkConfig {
    /// Allow embedding and chat endpoints that are not on this machine.
    pub allow_remote: bool,
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        let cfg: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn load(path: &Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Config::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn validate(&self) -> Result<(), String> {
        let mut errors = Vec::new();
        if let Some(lang) = &self.language {
            if !matches!(lang.as_str(), "en" | "tr" | "auto") {
                errors.push(format!(
                    "language must be \"en\", \"tr\" or \"auto\", not {lang:?}"
                ));
            }
        }
        if self.index.chunk_chars < 200 {
            errors.push("index.chunk_chars must be at least 200".to_string());
        }
        if self.index.overlap_chars * 2 > self.index.chunk_chars {
            errors
                .push("index.overlap_chars must be at most half of index.chunk_chars".to_string());
        }
        if self.search.limit == 0 {
            errors.push("search.limit must be at least 1".to_string());
        }
        if let Some(e) = &self.embeddings {
            if e.model.trim().is_empty() {
                errors.push("embeddings.model is empty".to_string());
            }
            if e.batch_size == 0 {
                errors.push("embeddings.batch_size must be at least 1".to_string());
            }
            if let Err(msg) = crate::llm::parse_url(&e.url) {
                errors.push(format!("embeddings.url: {msg}"));
            }
        }
        if let Some(c) = &self.chat {
            if c.passages == 0 {
                errors.push("chat.passages must be at least 1".to_string());
            }
            if let Err(msg) = crate::llm::parse_url(&c.url) {
                errors.push(format!("chat.url: {msg}"));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }
}

/// The per-user configuration file, used when the folder has none:
/// `$XDG_CONFIG_HOME/askdir/askdir.toml`, `~/.config/askdir/askdir.toml`,
/// or `%APPDATA%\askdir\askdir.toml` on Windows.
pub fn global_config_path() -> Option<PathBuf> {
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return Some(PathBuf::from(appdata).join("askdir").join(CONFIG_FILE));
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("askdir").join(CONFIG_FILE));
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(
        PathBuf::from(home)
            .join(".config")
            .join("askdir")
            .join(CONFIG_FILE),
    )
}

/// Finds the configuration: an explicit path, else `askdir.toml` in the
/// folder root, else the global file, else built-in defaults.
pub fn load_for(root: &Path, explicit: Option<&Path>) -> Result<(Config, Option<PathBuf>), String> {
    if let Some(p) = explicit {
        return Ok((Config::load(p)?, Some(p.to_path_buf())));
    }
    let local = root.join(CONFIG_FILE);
    if local.is_file() {
        return Ok((Config::load(&local)?, Some(local)));
    }
    if let Some(global) = global_config_path().filter(|p| p.is_file()) {
        return Ok((Config::load(&global)?, Some(global)));
    }
    Ok((Config::default(), None))
}

/// Looks for an index file in `start` and its parents.
pub fn find_index(start: &Path) -> Option<PathBuf> {
    let mut dir = Some(start);
    while let Some(d) = dir {
        let candidate = d.join(INDEX_FILE);
        if candidate.is_file() {
            return Some(candidate);
        }
        dir = d.parent();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_config_parses() {
        let cfg = Config::parse(EXAMPLE_CONFIG).unwrap();
        assert!(cfg.chat.is_some());
        assert!(cfg.embeddings.is_none());
        assert!(!cfg.network.allow_remote);
    }

    #[test]
    fn unknown_keys_and_bad_values_are_rejected() {
        assert!(Config::parse("languag = \"en\"").is_err());
        let err = Config::parse("language = \"de\"\n[index]\nchunk_chars = 50").unwrap_err();
        assert!(
            err.contains("language") && err.contains("chunk_chars"),
            "{err}"
        );
        let err = Config::parse("[chat]\nurl = \"ftp://x\"").unwrap_err();
        assert!(err.contains("chat.url"), "{err}");
    }

    #[test]
    fn defaults_without_a_file() {
        let cfg = Config::parse("").unwrap();
        assert_eq!(cfg.search.limit, 10);
        assert_eq!(cfg.index.max_file_bytes(), 25 * 1024 * 1024);
        let cfg = Config::parse("[chat]\nmodel = \"m\"").unwrap();
        let chat = cfg.chat.unwrap();
        assert_eq!(chat.api, Api::Ollama);
        assert_eq!(chat.url, "http://127.0.0.1:11434");
    }
}
