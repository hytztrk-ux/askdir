use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand, ValueEnum};
use serde_json::{json, Value};

use askdir::ask;
use askdir::config::{self, Config, EXAMPLE_CONFIG, INDEX_FILE};
use askdir::i18n::{fill, Lang, Texts};
use askdir::indexer::{self, Report};
use askdir::llm::{Chat, Embedder, LlmError};
use askdir::search::{self, location, snippet, Hit, Mode};
use askdir::store::Store;

/// Ask questions about a folder of documents, on your own machine.
///
/// askdir indexes a folder into a single SQLite file next to your data,
/// searches it without any model, and answers questions with citations
/// through a model that runs locally (Ollama, llama.cpp, LM Studio, ...).
#[derive(Parser)]
#[command(
    name = "askdir",
    bin_name = "askdir",
    version,
    about,
    long_about,
    after_help = "Exit codes: 0 success, 1 nothing found (no matching passages, or the documents do not contain the answer), 2 usage, configuration or index error, 3 model server error."
)]
struct Cli {
    /// Start looking for the index here instead of the current directory.
    #[arg(short = 'C', long, global = true, value_name = "DIR")]
    dir: Option<PathBuf>,

    /// Use this index file instead of `.askdir.db` in the folder.
    #[arg(long, global = true, env = "ASKDIR_INDEX", value_name = "FILE")]
    index: Option<PathBuf>,

    /// Use this configuration file.
    #[arg(short, long, global = true, env = "ASKDIR_CONFIG", value_name = "FILE")]
    config: Option<PathBuf>,

    /// Language of the output (default: from the config or the system).
    #[arg(long, global = true, value_enum)]
    lang: Option<LangArg>,

    /// When to use colors.
    #[arg(long, global = true, value_enum, default_value_t = ColorArg::Auto)]
    color: ColorArg,

    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum LangArg {
    En,
    Tr,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ColorArg {
    Auto,
    Always,
    Never,
}

#[derive(Subcommand)]
enum Command {
    /// Write a commented askdir.toml into the folder (or the global one).
    Init {
        /// Write the per-user config instead of one in the folder.
        #[arg(long)]
        global: bool,
        /// Overwrite an existing file.
        #[arg(long)]
        force: bool,
    },
    /// Index a folder, or bring an existing index up to date.
    Index {
        /// Folder to index (default: the current directory).
        dir: Option<PathBuf>,
        /// Throw away the existing index and start over.
        #[arg(long)]
        rebuild: bool,
        /// Do not compute embeddings, even if they are configured.
        #[arg(long)]
        no_embed: bool,
    },
    /// Search the index; needs no model.
    Search {
        /// What to look for.
        #[arg(required = true, num_args = 1..)]
        query: Vec<String>,
        /// Number of results.
        #[arg(short = 'n', long)]
        limit: Option<usize>,
        /// Use keywords only, even if embeddings are configured.
        #[arg(long)]
        keyword_only: bool,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Ask a question; answered by your local model from the indexed passages.
    Ask {
        /// The question.
        #[arg(required = true, num_args = 1..)]
        question: Vec<String>,
        /// Chat model to use (overrides the config).
        #[arg(short, long)]
        model: Option<String>,
        /// Number of passages sent to the model.
        #[arg(short = 'k', long)]
        passages: Option<usize>,
        /// Print JSON (the answer is not streamed).
        #[arg(long)]
        json: bool,
    },
    /// Ask several questions in a row, with follow-ups.
    Chat {
        /// Chat model to use (overrides the config).
        #[arg(short, long)]
        model: Option<String>,
        /// Number of passages sent with each question.
        #[arg(short = 'k', long)]
        passages: Option<usize>,
    },
    /// Show what is indexed and what changed since.
    Status {
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Re-index whenever files change (checks every few seconds).
    Watch {
        /// Folder to watch (default: the current directory).
        dir: Option<PathBuf>,
        /// Seconds between checks.
        #[arg(long, default_value_t = 10)]
        interval: u64,
    },
}

/// An error and its exit code: 2 for usage, config and index problems,
/// 3 when a model server failed.
struct Failure {
    code: u8,
    message: String,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure { code: 2, message }
    }
}

type CmdResult = Result<ExitCode, Failure>;

struct Ui {
    t: &'static Texts,
    color: bool,
}

impl Ui {
    fn paint(&self, code: &str, s: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    fn bold(&self, s: &str) -> String {
        self.paint("1", s)
    }
    fn dim(&self, s: &str) -> String {
        self.paint("2", s)
    }
    fn accent(&self, s: &str) -> String {
        self.paint("1;36", s)
    }
    fn warn(&self, s: &str) -> String {
        self.paint("33", s)
    }
    fn llm_failure(&self, e: &LlmError) -> Failure {
        let message = match e {
            LlmError::Remote { url, host } => fill(self.t.err_remote, &[url, host]),
            LlmError::Unreachable { url, detail } => fill(self.t.err_unreachable, &[url, detail]),
            other => other.to_string(),
        };
        Failure { code: 3, message }
    }
}

/// Where the folder, its index and its configuration are.
struct Ctx {
    root: PathBuf,
    index: PathBuf,
    cfg: Config,
    cfg_path: Option<PathBuf>,
}

fn absolute(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

fn detect_lang(cli: Option<LangArg>, cfg: Option<&str>) -> Lang {
    match cli {
        Some(LangArg::En) => return Lang::En,
        Some(LangArg::Tr) => return Lang::Tr,
        None => {}
    }
    match cfg {
        Some("en") => return Lang::En,
        Some("tr") => return Lang::Tr,
        _ => {}
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(var) {
            if !v.is_empty() {
                return Lang::from_locale(&v);
            }
        }
    }
    sys_locale::get_locale()
        .map(|l| Lang::from_locale(&l))
        .unwrap_or(Lang::En)
}

fn main() -> ExitCode {
    // Behave like other command-line tools when the output is piped into
    // something that exits early (`askdir search x | head`): end quietly
    // instead of panicking on a closed pipe.
    #[cfg(unix)]
    // SAFETY: called once at start-up, before any other threads exist.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = Cli::parse();
    // The language may come from the config, which depends on the folder;
    // load what we can without failing first.
    let start = absolute(cli.dir.as_deref().unwrap_or(Path::new(".")));
    let early_root = config::find_index(&start)
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or(start);
    let cfg_lang = config::load_for(&early_root, cli.config.as_deref())
        .ok()
        .and_then(|(c, _)| c.language);
    let lang = detect_lang(cli.lang, cfg_lang.as_deref());
    let color = match cli.color {
        ColorArg::Always => true,
        ColorArg::Never => false,
        ColorArg::Auto => std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none(),
    };
    let ui = Ui {
        t: lang.texts(),
        color,
    };

    let result = match &cli.command {
        Command::Init { global, force } => cmd_init(&cli, &ui, *global, *force),
        Command::Index {
            dir,
            rebuild,
            no_embed,
        } => cmd_index(&cli, &ui, dir.as_deref(), *rebuild, !*no_embed),
        Command::Search {
            query,
            limit,
            keyword_only,
            json,
        } => cmd_search(&cli, &ui, &query.join(" "), *limit, *keyword_only, *json),
        Command::Ask {
            question,
            model,
            passages,
            json,
        } => cmd_ask(
            &cli,
            &ui,
            &question.join(" "),
            model.as_deref(),
            *passages,
            *json,
        ),
        Command::Chat { model, passages } => cmd_chat(&cli, &ui, model.as_deref(), *passages),
        Command::Status { json } => cmd_status(&cli, &ui, *json),
        Command::Watch { dir, interval } => cmd_watch(&cli, &ui, dir.as_deref(), *interval),
    };
    match result {
        Ok(code) => code,
        Err(f) => {
            eprintln!("{}: {}", ui.t.error, f.message);
            ExitCode::from(f.code)
        }
    }
}

// ---------------------------------------------------------------------------
// Locating the index

fn index_ctx(cli: &Cli, dir: Option<&Path>) -> Result<Ctx, String> {
    let root = absolute(dir.or(cli.dir.as_deref()).unwrap_or(Path::new(".")));
    if !root.is_dir() {
        return Err(format!("{} is not a folder", root.display()));
    }
    let index = cli
        .index
        .as_deref()
        .map(absolute)
        .unwrap_or_else(|| root.join(INDEX_FILE));
    let (cfg, cfg_path) = config::load_for(&root, cli.config.as_deref())?;
    Ok(Ctx {
        root,
        index,
        cfg,
        cfg_path,
    })
}

/// Finds an existing index (explicit, or in the start folder or a parent)
/// and opens it.
fn open_ctx(cli: &Cli, ui: &Ui) -> Result<(Ctx, Store), String> {
    let start = absolute(cli.dir.as_deref().unwrap_or(Path::new(".")));
    let index = match cli.index.as_deref() {
        Some(p) => absolute(p),
        None => config::find_index(&start)
            .ok_or_else(|| fill(ui.t.err_no_index, &[&start.display()]))?,
    };
    let store = Store::open_existing(&index)?;
    let root = match store.meta("root")? {
        Some(r) => PathBuf::from(r),
        None => index.parent().map(Path::to_path_buf).unwrap_or(start),
    };
    let (cfg, cfg_path) = config::load_for(&root, cli.config.as_deref())?;
    Ok((
        Ctx {
            root,
            index,
            cfg,
            cfg_path,
        },
        store,
    ))
}

fn skip_list(ctx: &Ctx) -> Vec<PathBuf> {
    let mut v = vec![ctx.index.clone()];
    if let Some(p) = &ctx.cfg_path {
        v.push(absolute(p));
    }
    v
}

fn human_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn file_size(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

/// Formats a Unix time as `YYYY-MM-DD HH:MM UTC`.
fn format_time(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        rem / 3600,
        rem % 3600 / 60
    )
}

// ---------------------------------------------------------------------------
// init

fn cmd_init(cli: &Cli, ui: &Ui, global: bool, force: bool) -> CmdResult {
    let path = if let Some(p) = &cli.config {
        p.clone()
    } else if global {
        config::global_config_path().ok_or_else(|| ui.t.err_no_home.to_string())?
    } else {
        absolute(cli.dir.as_deref().unwrap_or(Path::new("."))).join(config::CONFIG_FILE)
    };
    if path.exists() && !force {
        return Err(fill(ui.t.err_exists, &[&path.display()]).into());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    std::fs::write(&path, EXAMPLE_CONFIG)
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!("{}", fill(ui.t.init_wrote, &[&path.display()]));
    println!("{}", ui.t.init_next);
    Ok(ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// index

fn run_index(
    ctx: &Ctx,
    store: &Store,
    rebuild: bool,
    embed: bool,
    progress: bool,
    ui: &Ui,
) -> Result<Report, String> {
    let mut last_print = std::time::Instant::now();
    let mut cb = |done: usize, total: usize| {
        if done == total || last_print.elapsed() > Duration::from_millis(150) {
            eprint!("\r{}", fill(ui.t.index_progress, &[&done, &total]));
            let _ = std::io::stderr().flush();
            last_print = std::time::Instant::now();
        }
    };
    let opts = indexer::Options {
        rebuild,
        embed,
        allow_remote: ctx.cfg.network.allow_remote,
        skip: skip_list(ctx),
        progress: if progress { Some(&mut cb) } else { None },
    };
    let report = indexer::run(store, &ctx.root, &ctx.cfg, opts);
    if progress {
        eprint!("\r\x1b[2K");
    }
    let report = report?;
    let index_in_root = ctx.index.parent() == Some(ctx.root.as_path());
    if !index_in_root {
        store.set_meta("root", &ctx.root.to_string_lossy())?;
    }
    Ok(report)
}

fn print_report(ui: &Ui, ctx: &Ctx, r: &Report) {
    let t = ui.t;
    println!(
        "{}",
        ui.bold(&fill(
            t.index_done,
            &[
                &ctx.root.display(),
                &format!("{:.1}", r.elapsed_ms as f64 / 1000.0)
            ]
        ))
    );
    if r.rebuilt {
        println!("  {}", t.index_rebuilt);
    }
    println!(
        "  {}",
        fill(
            t.index_counts,
            &[
                &r.new,
                &r.changed,
                &r.unchanged,
                &r.removed,
                &r.passages_added
            ]
        )
    );
    if !r.no_text.is_empty() {
        println!("  {}", ui.warn(&fill(t.index_no_text, &[&r.no_text.len()])));
        for p in r.no_text.iter().take(10) {
            println!("    {p}");
        }
        if r.no_text.len() > 10 {
            println!("    {}", fill(t.and_more, &[&(r.no_text.len() - 10)]));
        }
    }
    if !r.failed.is_empty() {
        println!("  {}", ui.warn(&fill(t.index_failed, &[&r.failed.len()])));
        for (p, e) in r.failed.iter().take(10) {
            println!("    {p}: {e}");
        }
        if r.failed.len() > 10 {
            println!("    {}", fill(t.and_more, &[&(r.failed.len() - 10)]));
        }
    }
    if !r.too_large.is_empty() {
        println!(
            "  {}",
            fill(
                t.index_too_large,
                &[
                    &r.too_large.len(),
                    &format!("{}", ctx.cfg.index.max_file_mb)
                ]
            )
        );
        for (p, size) in r.too_large.iter().take(10) {
            println!("    {p} ({})", human_size(*size));
        }
    }
    for e in r.walk_errors.iter().take(5) {
        println!("  {}", ui.warn(e));
    }
    if let Some(ecfg) = &ctx.cfg.embeddings {
        match &r.embed_error {
            None => println!("  {}", fill(t.index_embedded, &[&r.embedded, &ecfg.model])),
            Some(e) => {
                println!("  {}", fill(t.index_embedded, &[&r.embedded, &ecfg.model]));
                eprintln!(
                    "{}",
                    ui.warn(&fill(t.index_embed_failed, &[&ui.llm_failure(e).message]))
                );
            }
        }
    }
    println!(
        "  {}",
        ui.dim(&fill(
            t.index_file,
            &[&ctx.index.display(), &human_size(file_size(&ctx.index))]
        ))
    );
}

fn cmd_index(cli: &Cli, ui: &Ui, dir: Option<&Path>, rebuild: bool, embed: bool) -> CmdResult {
    let ctx = index_ctx(cli, dir)?;
    let store = Store::open(&ctx.index)?;
    let progress = std::io::stderr().is_terminal();
    let report = run_index(&ctx, &store, rebuild, embed, progress, ui)?;
    print_report(ui, &ctx, &report);
    Ok(ExitCode::SUCCESS)
}

fn cmd_watch(cli: &Cli, ui: &Ui, dir: Option<&Path>, interval: u64) -> CmdResult {
    let ctx = index_ctx(cli, dir)?;
    let store = Store::open(&ctx.index)?;
    let report = run_index(
        &ctx,
        &store,
        false,
        true,
        std::io::stderr().is_terminal(),
        ui,
    )?;
    print_report(ui, &ctx, &report);
    println!("{}", fill(ui.t.watch_start, &[&interval.max(1)]));
    loop {
        std::thread::sleep(Duration::from_secs(interval.max(1)));
        let r = run_index(&ctx, &store, false, true, false, ui)?;
        if r.new + r.changed + r.removed + r.embedded > 0 || r.embed_error.is_some() {
            println!(
                "{} {}",
                ui.dim(&format_time(indexer::now_secs())),
                fill(
                    ui.t.index_counts,
                    &[
                        &r.new,
                        &r.changed,
                        &r.unchanged,
                        &r.removed,
                        &r.passages_added
                    ]
                )
            );
            if let Some(e) = &r.embed_error {
                eprintln!(
                    "{}",
                    ui.warn(&fill(
                        ui.t.index_embed_failed,
                        &[&ui.llm_failure(e).message]
                    ))
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// search

fn embedder_for(ctx: &Ctx, ui: &Ui, keyword_only: bool) -> Result<Option<Embedder>, Failure> {
    if keyword_only {
        return Ok(None);
    }
    match &ctx.cfg.embeddings {
        None => Ok(None),
        Some(e) => Embedder::new(e, ctx.cfg.network.allow_remote)
            .map(Some)
            .map_err(|err| ui.llm_failure(&err)),
    }
}

fn run_search(
    ctx: &Ctx,
    store: &Store,
    ui: &Ui,
    query: &str,
    limit: usize,
    keyword_only: bool,
) -> Result<search::Outcome, Failure> {
    let embedder = embedder_for(ctx, ui, keyword_only)?;
    let outcome = search::search(
        store,
        query,
        limit,
        embedder.as_ref(),
        ctx.cfg.search.min_similarity,
    )?;
    if let Some(e) = &outcome.vector_error {
        eprintln!(
            "{}",
            ui.warn(&fill(
                ui.t.search_vector_failed,
                &[&ui.llm_failure(e).message]
            ))
        );
    }
    Ok(outcome)
}

fn char_offset(s: &str, byte: usize) -> usize {
    s[..byte].chars().count()
}

fn hit_json(rank: usize, hit: &Hit, terms: &[String]) -> Value {
    let p = &hit.passage;
    let snip = snippet(&p.text, terms, 240);
    let marks: Vec<[usize; 2]> = snip
        .marks
        .iter()
        .map(|&(a, b)| [char_offset(&snip.text, a), char_offset(&snip.text, b)])
        .collect();
    json!({
        "rank": rank,
        "path": p.path,
        "kind": p.kind,
        "location": location(p),
        "line_start": p.line_start,
        "line_end": p.line_end,
        "page_start": p.page_start,
        "page_end": p.page_end,
        "heading": p.heading,
        "score": hit.score,
        "keyword_rank": hit.keyword_rank,
        "vector_rank": hit.vector_rank,
        "similarity": hit.similarity,
        "snippet": snip.text,
        "highlights": marks,
        "text": p.text,
    })
}

fn print_hit(ui: &Ui, rank: usize, hit: &Hit, terms: &[String]) {
    let p = &hit.passage;
    let mut head = format!("{} {}", ui.dim(&format!("{rank:>2}.")), ui.bold(&p.path));
    let loc = location(p);
    if !loc.is_empty() {
        head.push_str(&format!("  {}", ui.dim(&loc)));
    }
    if let Some(h) = &p.heading {
        head.push_str(&format!("  {}", ui.dim(&format!("§ {h}"))));
    }
    println!("{head}");
    let snip = snippet(&p.text, terms, 240);
    let mut line = String::new();
    let mut pos = 0;
    for &(a, b) in &snip.marks {
        line.push_str(&snip.text[pos..a]);
        let word = &snip.text[a..b];
        if ui.color {
            line.push_str(&ui.accent(word));
        } else {
            line.push_str(&format!("[{word}]"));
        }
        pos = b;
    }
    line.push_str(&snip.text[pos..]);
    for l in wrap(&line, 96) {
        println!("    {l}");
    }
}

/// Wraps on spaces at roughly `width` visible characters (ANSI codes are
/// not counted).
fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut cur_len = 0usize;
    for word in s.split(' ') {
        let visible = visible_len(word);
        if cur_len > 0 && cur_len + 1 + visible > width {
            lines.push(std::mem::take(&mut cur));
            cur_len = 0;
        }
        if cur_len > 0 {
            cur.push(' ');
            cur_len += 1;
        }
        cur.push_str(word);
        cur_len += visible;
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

fn visible_len(s: &str) -> usize {
    let mut n = 0;
    let mut in_esc = false;
    for c in s.chars() {
        if in_esc {
            if c == 'm' {
                in_esc = false;
            }
        } else if c == '\x1b' {
            in_esc = true;
        } else {
            n += 1;
        }
    }
    n
}

fn cmd_search(
    cli: &Cli,
    ui: &Ui,
    query: &str,
    limit: Option<usize>,
    keyword_only: bool,
    json_out: bool,
) -> CmdResult {
    let (ctx, store) = open_ctx(cli, ui)?;
    let limit = limit.unwrap_or(ctx.cfg.search.limit).max(1);
    let outcome = run_search(&ctx, &store, ui, query, limit, keyword_only)?;
    if json_out {
        let results: Vec<Value> = outcome
            .hits
            .iter()
            .enumerate()
            .map(|(i, h)| hit_json(i + 1, h, &outcome.terms))
            .collect();
        let doc = json!({
            "query": query,
            "mode": outcome.mode.as_str(),
            "terms": outcome.terms,
            "results": results,
            "warning": outcome.vector_error.as_ref().map(|e| e.to_string()),
        });
        println!("{}", serde_json::to_string_pretty(&doc).unwrap_or_default());
    } else if outcome.hits.is_empty() {
        println!("{}", fill(ui.t.search_none, &[&query]));
    } else {
        for (i, hit) in outcome.hits.iter().enumerate() {
            if i > 0 {
                println!();
            }
            print_hit(ui, i + 1, hit, &outcome.terms);
        }
        println!();
        let mode = match outcome.mode {
            Mode::Keyword => ui.t.mode_keyword,
            Mode::Hybrid => ui.t.mode_hybrid,
        };
        println!(
            "{}",
            ui.dim(&fill(ui.t.search_summary, &[&outcome.hits.len(), &mode]))
        );
    }
    Ok(if outcome.hits.is_empty() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

// ---------------------------------------------------------------------------
// ask and chat

fn chat_client(
    ctx: &Ctx,
    ui: &Ui,
    model: Option<&str>,
    passages: Option<usize>,
) -> Result<(Chat, usize), Failure> {
    let mut cfg = ctx.cfg.chat.clone().unwrap_or_default();
    if let Some(m) = model {
        cfg.model = m.to_string();
    }
    if cfg.model.trim().is_empty() {
        return Err(ui.t.err_no_chat_model.to_string().into());
    }
    let k = passages.unwrap_or(cfg.passages).max(1);
    let chat = Chat::new(&cfg, ctx.cfg.network.allow_remote).map_err(|e| ui.llm_failure(&e))?;
    Ok((chat, k))
}

fn print_sources(ui: &Ui, hits: &[Hit], cited: &[usize], not_found: bool) {
    if hits.is_empty() {
        return;
    }
    let (title, list): (&str, Vec<usize>) = if !not_found && !cited.is_empty() {
        (ui.t.ask_sources, cited.to_vec())
    } else {
        (ui.t.ask_passages_given, (1..=hits.len()).collect())
    };
    println!();
    println!("{}", ui.bold(title));
    for n in list {
        println!(
            "  {} {}",
            ui.accent(&format!("[{n}]")),
            ask::source_label(&hits[n - 1])
        );
    }
}

struct Answer {
    text: String,
    not_found: bool,
    cited: Vec<usize>,
}

/// Retrieves passages, asks the model, streams the answer to stdout (unless
/// `quiet`), and returns it.
fn answer_question(
    ui: &Ui,
    chat: &Chat,
    question: &str,
    hits: &[Hit],
    history: &[(String, String)],
    quiet: bool,
) -> Result<Answer, Failure> {
    let messages = ask::messages(question, hits, history);
    let mut filter = ask::MarkerFilter::default();
    let mut out = std::io::stdout();
    let mut on_token = |piece: &str| {
        if quiet {
            return;
        }
        let shown = filter.push(piece);
        if !shown.is_empty() {
            let _ = out.write_all(shown.as_bytes());
            let _ = out.flush();
        }
    };
    let text = chat
        .stream(&messages, &mut on_token)
        .map_err(|e| ui.llm_failure(&e))?;
    let not_found = if quiet {
        ask::is_not_found(&text)
    } else {
        let (rest, nf) = filter.finish();
        if nf {
            println!("{}", ui.warn(ui.t.ask_not_found));
        } else {
            print!("{rest}");
            if !text.ends_with('\n') {
                println!();
            }
        }
        nf
    };
    let cited = if not_found {
        Vec::new()
    } else {
        ask::citations(&text, hits.len())
    };
    Ok(Answer {
        text,
        not_found,
        cited,
    })
}

fn cmd_ask(
    cli: &Cli,
    ui: &Ui,
    question: &str,
    model: Option<&str>,
    passages: Option<usize>,
    json_out: bool,
) -> CmdResult {
    let (ctx, store) = open_ctx(cli, ui)?;
    let (chat, k) = chat_client(&ctx, ui, model, passages)?;
    let outcome = run_search(&ctx, &store, ui, question, k, false)?;
    let hits = outcome.hits;
    let sources = |cited: &[usize]| -> Vec<Value> {
        hits.iter()
            .enumerate()
            .map(|(i, h)| {
                json!({
                    "n": i + 1,
                    "path": h.passage.path,
                    "location": location(&h.passage),
                    "heading": h.passage.heading,
                    "cited": cited.contains(&(i + 1)),
                    "text": h.passage.text,
                })
            })
            .collect()
    };
    if hits.is_empty() {
        if json_out {
            let doc = json!({
                "question": question, "answer": Value::Null, "answered": false,
                "reason": "no_passages", "model": chat.model(), "mode": outcome.mode.as_str(),
                "citations": [], "sources": [],
            });
            println!("{}", serde_json::to_string_pretty(&doc).unwrap_or_default());
        } else {
            println!("{}", ui.t.ask_no_passages);
        }
        return Ok(ExitCode::from(1));
    }
    if !json_out {
        eprintln!(
            "{}",
            ui.dim(&fill(ui.t.ask_asking, &[&chat.model(), &hits.len()]))
        );
    }
    let answer = answer_question(ui, &chat, question, &hits, &[], json_out)?;
    if json_out {
        let doc = json!({
            "question": question,
            "answer": if answer.not_found { Value::Null } else { Value::String(answer.text.trim().to_string()) },
            "answered": !answer.not_found,
            "reason": if answer.not_found { Value::String("not_in_documents".into()) } else { Value::Null },
            "model": chat.model(),
            "mode": outcome.mode.as_str(),
            "citations": answer.cited,
            "sources": sources(&answer.cited),
        });
        println!("{}", serde_json::to_string_pretty(&doc).unwrap_or_default());
    } else {
        print_sources(ui, &hits, &answer.cited, answer.not_found);
    }
    Ok(if answer.not_found {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn cmd_chat(cli: &Cli, ui: &Ui, model: Option<&str>, passages: Option<usize>) -> CmdResult {
    let (ctx, store) = open_ctx(cli, ui)?;
    let (chat, k) = chat_client(&ctx, ui, model, passages)?;
    let interactive = std::io::stdin().is_terminal();
    println!(
        "{}",
        ui.dim(&fill(
            ui.t.chat_intro,
            &[&ctx.root.display(), &chat.model()]
        ))
    );
    let mut history: Vec<(String, String)> = Vec::new();
    let mut last_hits: Vec<Hit> = Vec::new();
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    loop {
        if interactive {
            print!("{} ", ui.accent(">"));
            let _ = std::io::stdout().flush();
        }
        let Some(Ok(line)) = lines.next() else { break };
        let q = line.trim();
        match q {
            "" | "/quit" | "/exit" | "/q" => break,
            "/sources" => {
                print_sources(ui, &last_hits, &[], true);
                continue;
            }
            "/clear" => {
                history.clear();
                println!("{}", ui.dim(ui.t.chat_cleared));
                continue;
            }
            _ => {}
        }
        if !interactive {
            println!("{} {q}", ui.accent(">"));
        }
        let query = ask::retrieval_query(q, &history);
        let hits = run_search(&ctx, &store, ui, &query, k, false)?.hits;
        if hits.is_empty() {
            println!("{}", ui.t.ask_no_passages);
            println!();
            continue;
        }
        match answer_question(ui, &chat, q, &hits, &history, false) {
            Ok(answer) => {
                print_sources(ui, &hits, &answer.cited, answer.not_found);
                history.push((q.to_string(), answer.text));
                // Keep the conversation short enough for small context windows.
                if history.len() > 6 {
                    history.remove(0);
                }
            }
            Err(f) => eprintln!("{}: {}", ui.t.error, f.message),
        }
        last_hits = hits;
        println!();
    }
    Ok(ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// status

fn cmd_status(cli: &Cli, ui: &Ui, json_out: bool) -> CmdResult {
    let (ctx, store) = open_ctx(cli, ui)?;
    let t = ui.t;
    let model = ctx.cfg.embeddings.as_ref().map(|e| e.model.as_str());
    let stats = store.stats(model)?;
    let (new, modified, deleted) = indexer::stale(&store, &ctx.root, &ctx.cfg, &skip_list(&ctx))?;
    let size = file_size(&ctx.index);
    let chat = ctx.cfg.chat.as_ref().filter(|c| !c.model.trim().is_empty());
    let last_run: Option<i64> = store
        .meta("last_index")?
        .and_then(|v| v.parse().ok())
        .or(stats.last_indexed);
    if json_out {
        let doc = json!({
            "root": ctx.root,
            "index": ctx.index,
            "index_bytes": size,
            "config": ctx.cfg_path,
            "files": stats.files,
            "files_without_text": stats.files_without_text,
            "passages": stats.passages,
            "embeddings": ctx.cfg.embeddings.as_ref().map(|e| json!({
                "model": e.model, "api": e.api.as_str(), "url": e.url,
                "embedded": stats.embedded, "missing": stats.passages - stats.embedded,
            })),
            "chat": chat.map(|c| json!({ "model": c.model, "api": c.api.as_str(), "url": c.url })),
            "allow_remote": ctx.cfg.network.allow_remote,
            "last_indexed": last_run,
            "stale": { "new": new, "modified": modified, "deleted": deleted },
        });
        println!("{}", serde_json::to_string_pretty(&doc).unwrap_or_default());
        return Ok(ExitCode::SUCCESS);
    }
    let row =
        |label: &str, value: String| println!("{}  {value}", ui.bold(&format!("{label:<12}")));
    row(t.st_folder, ctx.root.display().to_string());
    row(
        t.st_index,
        format!("{} ({})", ctx.index.display(), human_size(size)),
    );
    row(
        t.st_config,
        ctx.cfg_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| t.st_defaults.to_string()),
    );
    row(
        t.st_files,
        fill(t.st_files_value, &[&stats.files, &stats.files_without_text]),
    );
    row(t.st_passages, stats.passages.to_string());
    row(
        t.st_embeddings,
        match &ctx.cfg.embeddings {
            Some(e) => fill(
                t.st_embeddings_value,
                &[&stats.embedded, &stats.passages, &e.model],
            ),
            None => t.st_embeddings_off.to_string(),
        },
    );
    row(
        t.st_chat,
        match chat {
            Some(c) => fill(t.st_chat_value, &[&c.model, &c.api.as_str(), &c.url]),
            None => t.st_chat_off.to_string(),
        },
    );
    row(
        t.st_last,
        last_run.map(format_time).unwrap_or_else(|| "-".into()),
    );
    row(
        t.st_changes,
        if new + modified + deleted == 0 {
            t.st_up_to_date.to_string()
        } else {
            ui.warn(&fill(t.st_stale, &[&new, &modified, &deleted]))
        },
    );
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_formatting() {
        assert_eq!(format_time(0), "1970-01-01 00:00 UTC");
        assert_eq!(format_time(1_795_380_911), "2026-11-22 20:55 UTC");
        assert_eq!(format_time(951_782_400), "2000-02-29 00:00 UTC");
    }

    #[test]
    fn wrapping_ignores_ansi() {
        let s = "\x1b[1;36mword\x1b[0m another word here";
        assert_eq!(wrap(s, 12).len(), 2);
    }
}
