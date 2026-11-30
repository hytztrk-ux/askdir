//! Runs the real `askdir` binary: commands, output, languages, exit codes.

mod common;

use common::*;
use serde_json::Value;

fn folder() -> (tempfile::TempDir, std::path::PathBuf) {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("docs");
    write(
        &dir,
        "lease.md",
        "# Lease\n\n## Termination\n\nThe tenant may terminate the lease with two months notice.\n",
    );
    write(
        &dir,
        "notes/kira.md",
        "# Kira\n\nKiracı sözleşmeyi iki ay önceden bildirerek feshedebilir.\n",
    );
    (home, dir)
}

#[test]
fn help_is_available_for_every_command() {
    let home = tempfile::tempdir().unwrap();
    for cmd in ["init", "index", "search", "ask", "chat", "status", "watch"] {
        let out = askdir(home.path()).args([cmd, "--help"]).output().unwrap();
        assert!(out.status.success(), "{cmd}");
        assert!(stdout(&out).contains("Usage: askdir"), "{cmd}");
    }
    let out = askdir(home.path()).arg("--version").output().unwrap();
    assert_eq!(stdout(&out).trim(), "askdir 0.1.0");
    let out = askdir(home.path()).arg("frobnicate").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn init_writes_the_example_and_refuses_to_overwrite() {
    let (home, dir) = folder();
    let out = askdir(home.path())
        .arg("init")
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let written = std::fs::read_to_string(dir.join("askdir.toml")).unwrap();
    assert_eq!(written, askdir::config::EXAMPLE_CONFIG);

    let out = askdir(home.path())
        .arg("init")
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("already exists"));
    let out = askdir(home.path())
        .args(["init", "--force"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(out.status.success());

    let out = askdir(home.path())
        .args(["init", "--global"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let global = home.path().join("xdg").join("askdir").join("askdir.toml");
    #[cfg(not(windows))]
    assert!(global.is_file());
    #[cfg(windows)]
    assert!(
        home.path()
            .join("appdata")
            .join("askdir")
            .join("askdir.toml")
            .is_file()
            || global.is_file()
    );
}

#[test]
fn index_then_search_with_highlights_and_exit_codes() {
    let (home, dir) = folder();
    let out = askdir(home.path()).arg("index").arg(&dir).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(
        text.contains("2 new, 0 changed, 0 unchanged, 0 removed; 2 passages added"),
        "{text}"
    );
    assert!(dir.join(".askdir.db").is_file());

    let out = askdir(home.path())
        .args(["search", "terminate", "notice"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(
        text.contains(" 1. lease.md  L5  § Lease > Termination"),
        "{text}"
    );
    assert!(
        text.contains("may [terminate] the lease with two months [notice]."),
        "{text}"
    );
    assert!(text.contains("1 result(s), keyword search"), "{text}");

    let out = askdir(home.path())
        .args(["search", "zebra"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout(&out).contains("No passages match \"zebra\"."));

    // Forced colors use ANSI codes instead of brackets.
    let out = askdir(home.path())
        .args(["--color", "always", "search", "terminate"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(stdout(&out).contains("\x1b[1;36mterminate\x1b[0m"));
}

#[test]
fn search_from_a_subfolder_finds_the_index_above() {
    let (home, dir) = folder();
    assert!(askdir(home.path())
        .arg("index")
        .arg(&dir)
        .output()
        .unwrap()
        .status
        .success());
    let out = askdir(home.path())
        .args(["search", "--json", "KİRACI"])
        .current_dir(dir.join("notes"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["mode"], "keyword");
    assert_eq!(v["terms"], serde_json::json!(["kiraci"]));
    let r = &v["results"][0];
    assert_eq!(r["path"], "notes/kira.md");
    assert_eq!(r["heading"], "Kira");
    // Highlight offsets are in characters of the snippet.
    let snip: Vec<char> = r["snippet"].as_str().unwrap().chars().collect();
    let h = &r["highlights"][0];
    let (a, b) = (
        h[0].as_u64().unwrap() as usize,
        h[1].as_u64().unwrap() as usize,
    );
    assert_eq!(snip[a..b].iter().collect::<String>(), "Kiracı");
}

#[test]
fn no_index_is_a_clear_error() {
    let home = tempfile::tempdir().unwrap();
    let out = askdir(home.path())
        .args(["search", "x"])
        .current_dir(home.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("no index found"), "{}", stderr(&out));
    assert!(stderr(&out).contains("askdir index"));
}

#[test]
fn status_reports_counts_and_staleness() {
    let (home, dir) = folder();
    assert!(askdir(home.path())
        .arg("index")
        .arg(&dir)
        .output()
        .unwrap()
        .status
        .success());
    let out = askdir(home.path())
        .arg("status")
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(text.contains("Files         2 (0 without text)"), "{text}");
    assert!(text.contains("Passages      2"), "{text}");
    assert!(
        text.contains("not configured (keyword search only)"),
        "{text}"
    );
    assert!(text.contains("up to date"), "{text}");

    write(&dir, "new.txt", "fresh");
    std::fs::remove_file(dir.join("lease.md")).unwrap();
    let out = askdir(home.path())
        .args(["status", "--json"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["files"], 2);
    assert_eq!(v["stale"]["new"], 1);
    assert_eq!(v["stale"]["deleted"], 1);
    assert!(v["index_bytes"].as_u64().unwrap() > 0);
    assert_eq!(v["chat"], Value::Null);
}

#[test]
fn turkish_output_by_flag_and_by_locale() {
    let (home, dir) = folder();
    let out = askdir(home.path())
        .args(["--lang", "tr", "index"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        stdout(&out).contains("2 yeni, 0 değişen, 0 aynı, 0 silinen; 2 pasaj eklendi"),
        "{}",
        stdout(&out)
    );

    let out = askdir(home.path())
        .env("LANG", "tr_TR.UTF-8")
        .args(["search", "kiraci"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        stdout(&out).contains("sonuç, anahtar kelime araması"),
        "{}",
        stdout(&out)
    );

    // The config can set the language too.
    write(&dir, "askdir.toml", "language = \"tr\"\n");
    let out = askdir(home.path())
        .arg("status")
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(stdout(&out).contains("Değişiklikler"), "{}", stdout(&out));
    // ...and the flag wins over it.
    let out = askdir(home.path())
        .args(["--lang", "en", "status"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(stdout(&out).contains("Changes"));
}

#[test]
fn ask_without_a_chat_model_explains_what_to_do() {
    let (home, dir) = folder();
    assert!(askdir(home.path())
        .arg("index")
        .arg(&dir)
        .output()
        .unwrap()
        .status
        .success());
    let out = askdir(home.path())
        .args(["ask", "terminate?"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("no chat model configured"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn invalid_config_is_reported_with_the_file_name() {
    let (home, dir) = folder();
    write(&dir, "askdir.toml", "[index]\nchunk_size = 10\n");
    let out = askdir(home.path())
        .arg("index")
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = stderr(&out);
    assert!(
        err.contains("askdir.toml") && err.contains("chunk_size"),
        "{err}"
    );
}

#[test]
fn index_file_can_live_outside_the_folder() {
    let (home, dir) = folder();
    let idx = home.path().join("elsewhere.db");
    let out = askdir(home.path())
        .arg("--index")
        .arg(&idx)
        .arg("index")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(idx.is_file());
    assert!(!dir.join(".askdir.db").exists());
    let out = askdir(home.path())
        .arg("--index")
        .arg(&idx)
        .args(["status", "--json"])
        .current_dir(home.path())
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["files"], 2);
    assert_eq!(v["stale"]["new"], 0, "{v}");
}

#[test]
fn rebuild_flag_starts_over() {
    let (home, dir) = folder();
    assert!(askdir(home.path())
        .arg("index")
        .arg(&dir)
        .output()
        .unwrap()
        .status
        .success());
    let out = askdir(home.path())
        .args(["index", "--rebuild"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let text = stdout(&out);
    assert!(text.contains("rebuilt from scratch"), "{text}");
    assert!(text.contains("2 new"), "{text}");
}

#[test]
fn watch_picks_up_new_files() {
    use std::io::{BufRead, BufReader};
    let (home, dir) = folder();
    let mut child = askdir(home.path())
        .args(["watch", "--interval", "1"])
        .current_dir(&dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let out = child.stdout.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let wait_for = |needle: &str| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while std::time::Instant::now() < deadline {
            if let Ok(line) = rx.recv_timeout(std::time::Duration::from_millis(200)) {
                if line.contains(needle) {
                    return true;
                }
            }
        }
        false
    };
    assert!(wait_for("Watching for changes every 1 s"));
    write(&dir, "added.txt", "a freshly added walrus");
    assert!(wait_for("1 new, 0 changed"));
    child.kill().unwrap();
    child.wait().unwrap();
    let out = askdir(home.path())
        .args(["search", "walrus"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(stdout(&out).contains("added.txt"));
}
