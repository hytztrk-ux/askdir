//! Embeddings, hybrid search and the ask/chat flow against local mock
//! servers that imitate Ollama and OpenAI-compatible APIs.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use serde_json::{json, Value};

const LEASE: &str = "# Lease\n\n## Ending the agreement\n\nThe tenant may terminate the agreement with two months written notice.\n";
const MANUAL: &str = "# Dishwasher\n\nRinse the filter under running water every week.\n";
const BUDGET: &str = "Quarterly budget review: spending is on track.\n";

struct Setup {
    home: tempfile::TempDir,
    dir: PathBuf,
}

fn setup(config: &str) -> Setup {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("docs");
    write(&dir, "lease.md", LEASE);
    write(&dir, "manual.md", MANUAL);
    write(&dir, "budget.txt", BUDGET);
    write(&dir, "askdir.toml", config);
    Setup { home, dir }
}

impl Setup {
    fn run(&self, args: &[&str]) -> std::process::Output {
        askdir(self.home.path())
            .args(args)
            .current_dir(&self.dir)
            .output()
            .unwrap()
    }
}

fn ollama_embed_server() -> MockServer {
    MockServer::start(|req| {
        assert_eq!(req.path, "/api/embed");
        let v = req.json();
        let inputs: Vec<String> = v["input"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap().to_string())
            .collect();
        let vecs: Vec<Vec<f32>> = inputs.iter().map(|s| mock_embed(s)).collect();
        Response::json(json!({ "model": v["model"], "embeddings": vecs }))
    })
}

#[test]
fn hybrid_search_finds_paraphrases_that_keywords_miss() {
    let embed = ollama_embed_server();
    let s = setup(&format!(
        "[embeddings]\napi = \"ollama\"\nurl = \"{}\"\nmodel = \"mock-embed\"\nbatch_size = 2\n",
        embed.url
    ));
    let out = s.run(&["index"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("3 passage(s) embedded with mock-embed"),
        "{}",
        stdout(&out)
    );
    // Batches of two: 3 passages need two requests.
    let reqs = embed.requests();
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[0].json()["model"], "mock-embed");
    assert_eq!(reqs[0].json()["input"].as_array().unwrap().len(), 2);

    // Keyword-only: "cancel the lease" matches nothing in the text...
    let out = s.run(&["search", "--keyword-only", "cancel my contract"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));

    // ...hybrid finds the termination clause through the vectors.
    let out = s.run(&["search", "--json", "cancel my contract"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["mode"], "hybrid");
    assert_eq!(v["results"][0]["path"], "lease.md");
    assert_eq!(v["results"][0]["keyword_rank"], Value::Null);
    assert_eq!(v["results"][0]["vector_rank"], 1);
    // Below min_similarity, unrelated passages are left out.
    assert_eq!(v["results"].as_array().unwrap().len(), 1);

    // A passage found by both rankings beats one found by only one.
    let out = s.run(&["search", "--json", "terminate notice budget"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["results"][0]["path"], "lease.md");
    assert_eq!(v["results"][0]["keyword_rank"], 1);
    assert_eq!(v["results"][0]["vector_rank"], 1);

    // Re-indexing does not embed again.
    let before = embed.requests().len();
    let out = s.run(&["index"]);
    assert!(
        stdout(&out).contains("0 passage(s) embedded"),
        "{}",
        stdout(&out)
    );
    // Only the query embeddings from the searches above were added.
    assert_eq!(embed.requests().len(), before);

    let out = s.run(&["status", "--json"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["embeddings"]["embedded"], 3);
    assert_eq!(v["embeddings"]["missing"], 0);
}

#[test]
fn openai_compatible_embeddings() {
    let embed = MockServer::start(|req| {
        assert_eq!(req.path, "/v1/embeddings");
        let v = req.json();
        let data: Vec<Value> = v["input"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .rev() // out of order on purpose; askdir sorts by index
            .map(|(i, s)| json!({ "object": "embedding", "index": i, "embedding": mock_embed(s.as_str().unwrap()) }))
            .collect();
        Response::json(json!({ "object": "list", "data": data }))
    });
    let s = setup(&format!(
        "[embeddings]\napi = \"openai\"\nurl = \"{}/v1\"\nmodel = \"m\"\n",
        embed.url
    ));
    assert!(s.run(&["index"]).status.success());
    let out = s.run(&["search", "--json", "how do I end the lease"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["mode"], "hybrid");
    assert_eq!(v["results"][0]["path"], "lease.md");
}

#[test]
fn embedding_server_down_falls_back_to_keywords() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let s = setup(&format!(
        "[embeddings]\nurl = \"http://127.0.0.1:{port}\"\nmodel = \"m\"\n"
    ));
    let out = s.run(&["index"]);
    assert!(out.status.success());
    assert!(
        stderr(&out).contains("embeddings stopped"),
        "{}",
        stderr(&out)
    );
    assert!(stderr(&out).contains("Is the model server running?"));
    let out = s.run(&["search", "filter"]);
    assert!(out.status.success());
    assert!(stderr(&out).contains("vector search unavailable"));
    assert!(stdout(&out).contains("manual.md"));
}

fn chat_config(url: &str, api: &str) -> String {
    format!("[chat]\napi = \"{api}\"\nurl = \"{url}\"\nmodel = \"mock-chat\"\npassages = 3\n")
}

#[test]
fn ask_streams_the_answer_and_lists_cited_sources_ollama() {
    let chat = MockServer::start(|req| {
        assert_eq!(req.path, "/api/chat");
        Response::stream(
            "application/x-ndjson",
            ollama_stream(&[
                "The tenant ",
                "must give two months ",
                "written notice [1].",
            ]),
        )
    });
    let s = setup(&chat_config(&chat.url, "ollama"));
    assert!(s.run(&["index"]).status.success());
    let out = s.run(&["ask", "How", "much", "notice", "to", "terminate?"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(
        text.starts_with("The tenant must give two months written notice [1].\n"),
        "{text}"
    );
    assert!(
        text.contains("Sources\n  [1] lease.md, L5, Lease > Ending the agreement"),
        "{text}"
    );
    assert!(
        stderr(&out).contains("Asking mock-chat with"),
        "{}",
        stderr(&out)
    );

    // What was sent: system rules, numbered passages, the question.
    let reqs = chat.requests();
    assert_eq!(reqs.len(), 1);
    let body = reqs[0].json();
    assert_eq!(body["model"], "mock-chat");
    assert_eq!(body["stream"], true);
    let msgs = body["messages"].as_array().unwrap();
    assert_eq!(msgs[0]["role"], "system");
    let system = msgs[0]["content"].as_str().unwrap();
    assert!(system.contains("Answer only from the passages"));
    assert!(system.contains("NOT_IN_DOCUMENTS"));
    let user = msgs[1]["content"].as_str().unwrap();
    assert!(
        user.contains("[1] (lease.md, L5, Lease > Ending the agreement)\nThe tenant may terminate"),
        "{user}"
    );
    assert!(user.ends_with("Question: How much notice to terminate?"));
}

#[test]
fn ask_streams_openai_sse_and_prints_tokens_before_the_end() {
    // The server sends the first token, then waits until the test has seen
    // it on askdir's stdout before sending the rest.
    let (seen_tx, seen_rx) = mpsc::channel::<()>();
    let seen_rx = Arc::new(Mutex::new(seen_rx));
    let waited = Arc::new(Mutex::new(None::<bool>));
    let waited2 = waited.clone();
    let chat = MockServer::start(move |req| {
        assert_eq!(req.path, "/v1/chat/completions");
        let rx = seen_rx.clone();
        let waited = waited2.clone();
        let mut r = Response::stream(
            "text/event-stream",
            openai_stream(&["Rinse the filter ", "weekly [1]."]),
        );
        r.gate = Some(Arc::new(move |i| {
            if i == 1 {
                let ok = rx
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(10))
                    .is_ok();
                *waited.lock().unwrap() = Some(ok);
            }
        }));
        r
    });
    let s = setup(&chat_config(&format!("{}/v1", chat.url), "openai"));
    assert!(s.run(&["index"]).status.success());
    let mut child = askdir(s.home.path())
        .args(["ask", "how often should I rinse the dishwasher filter"])
        .current_dir(&s.dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut got = Vec::new();
    let mut byte = [0u8; 1];
    // Read until the first token has arrived, then release the server.
    while !String::from_utf8_lossy(&got).contains("Rinse the filter") {
        use std::io::Read;
        let n = stdout.read(&mut byte).unwrap();
        assert!(
            n > 0,
            "stdout closed early: {:?}",
            String::from_utf8_lossy(&got)
        );
        got.push(byte[0]);
    }
    seen_tx.send(()).unwrap();
    let mut rest = String::new();
    BufReader::new(stdout)
        .lines()
        .for_each(|l| rest.push_str(&(l.unwrap() + "\n")));
    let status = child.wait().unwrap();
    assert!(status.success());
    assert_eq!(
        *waited.lock().unwrap(),
        Some(true),
        "first token was not printed before the stream ended"
    );
    let all = format!("{}{rest}", String::from_utf8_lossy(&got));
    assert!(all.starts_with("Rinse the filter weekly [1]."), "{all}");
    assert!(all.contains("Sources\n  [1] manual.md"), "{all}");
}

#[test]
fn not_in_the_documents_is_reported_and_exits_1() {
    let chat = MockServer::start(|_| {
        Response::stream(
            "application/x-ndjson",
            ollama_stream(&["NOT_IN", "_DOCU", "MENTS"]),
        )
    });
    let s = setup(&chat_config(&chat.url, "ollama"));
    assert!(s.run(&["index"]).status.success());
    let out = s.run(&["ask", "what is the deposit for the dishwasher lease?"]);
    assert_eq!(out.status.code(), Some(1));
    let text = stdout(&out);
    assert!(!text.contains("NOT_IN"), "{text}");
    assert!(
        text.contains("The indexed documents do not seem to contain the answer."),
        "{text}"
    );
    assert!(text.contains("Passages given to the model"), "{text}");

    let out = s.run(&[
        "ask",
        "--json",
        "what is the deposit for the dishwasher lease?",
    ]);
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["answered"], false);
    assert_eq!(v["reason"], "not_in_documents");
    assert_eq!(v["answer"], Value::Null);
    assert!(!v["sources"].as_array().unwrap().is_empty());

    // Turkish output.
    let out = s.run(&["--lang", "tr", "ask", "lease deposit?"]);
    assert!(stdout(&out).contains("Dizinlenen belgelerde bu sorunun cevabı yok gibi görünüyor."));
}

#[test]
fn no_matching_passages_means_no_request_to_the_model() {
    let chat =
        MockServer::start(|_| Response::stream("application/x-ndjson", ollama_stream(&["x"])));
    let s = setup(&chat_config(&chat.url, "ollama"));
    assert!(s.run(&["index"]).status.success());
    let out = s.run(&["ask", "quantum chromodynamics"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout(&out).contains("nothing was sent to the model"));
    assert!(chat.requests().is_empty());
}

#[test]
fn ask_json_contains_answer_citations_and_sources() {
    let chat = MockServer::start(|_| {
        Response::stream("application/x-ndjson", ollama_stream(&["Two months [1]."]))
    });
    let s = setup(&chat_config(&chat.url, "ollama"));
    assert!(s.run(&["index"]).status.success());
    let out = s.run(&["ask", "--json", "terminate notice"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["answer"], "Two months [1].");
    assert_eq!(v["answered"], true);
    assert_eq!(v["citations"], json!([1]));
    assert_eq!(v["sources"][0]["path"], "lease.md");
    assert_eq!(v["sources"][0]["cited"], true);
    assert_eq!(v["model"], "mock-chat");
}

#[test]
fn model_server_errors_exit_3() {
    let chat = MockServer::start(|_| Response {
        status: 404,
        content_type: "application/json",
        chunks: vec![
            json!({"error": "model \"mock-chat\" not found, try pulling it first"}).to_string(),
        ],
        gate: None,
    });
    let s = setup(&chat_config(&chat.url, "ollama"));
    assert!(s.run(&["index"]).status.success());
    let out = s.run(&["ask", "terminate"]);
    assert_eq!(out.status.code(), Some(3));
    assert!(
        stderr(&out).contains("HTTP 404: model \"mock-chat\" not found"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn remote_endpoints_are_refused_unless_allowed() {
    // 0.0.0.0 is not a loopback address; connecting to it fails quickly on
    // every platform, so the second half of the test does not hang.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let url = format!("http://0.0.0.0:{port}");
    let s = setup(&chat_config(&url, "ollama"));
    assert!(s.run(&["index"]).status.success());
    let out = s.run(&["ask", "terminate"]);
    assert_eq!(out.status.code(), Some(3));
    let err = stderr(&out);
    assert!(
        err.contains("is not on this machine (host 0.0.0.0)"),
        "{err}"
    );
    assert!(err.contains("allow_remote = true"), "{err}");

    // Also in Turkish.
    let out = s.run(&["--lang", "tr", "ask", "terminate"]);
    assert!(
        stderr(&out).contains("bu makinede değil"),
        "{}",
        stderr(&out)
    );

    // Embeddings are guarded the same way; the keyword index is still built.
    write(
        &s.dir,
        "askdir.toml",
        "[embeddings]\nurl = \"https://embeddings.example.com\"\nmodel = \"m\"\n",
    );
    let out = s.run(&["index"]);
    assert!(out.status.success());
    assert!(
        stderr(&out).contains("is not on this machine (host embeddings.example.com)"),
        "{}",
        stderr(&out)
    );

    // With allow_remote the guard steps aside and the connection is tried.
    write(
        &s.dir,
        "askdir.toml",
        format!(
            "{}\n[network]\nallow_remote = true\n",
            chat_config(&url, "ollama")
        ),
    );
    let out = s.run(&["ask", "terminate"]);
    assert_eq!(out.status.code(), Some(3));
    let err = stderr(&out);
    assert!(!err.contains("not on this machine"), "{err}");
    assert!(err.contains("cannot reach"), "{err}");
}

#[test]
fn chat_session_keeps_history_for_follow_ups() {
    let counter = Arc::new(Mutex::new(0));
    let c2 = counter.clone();
    let chat = MockServer::start(move |_| {
        let mut n = c2.lock().unwrap();
        *n += 1;
        let answer = if *n == 1 {
            "Two months notice [1]."
        } else {
            "By registered letter is not mentioned; only written notice [1]."
        };
        Response::stream("application/x-ndjson", ollama_stream(&[answer]))
    });
    let s = setup(&chat_config(&chat.url, "ollama"));
    assert!(s.run(&["index"]).status.success());
    let mut child = askdir(s.home.path())
        .arg("chat")
        .current_dir(&s.dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"How much notice to terminate?\nand how must it be sent?\n/quit\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(
        text.contains("> How much notice to terminate?\nTwo months notice [1]."),
        "{text}"
    );
    assert!(
        text.contains("> and how must it be sent?\nBy registered letter"),
        "{text}"
    );

    let reqs = chat.requests();
    assert_eq!(reqs.len(), 2);
    let msgs = reqs[1].json()["messages"].as_array().unwrap().clone();
    // system, previous question, previous answer, new question with passages
    assert_eq!(msgs.len(), 4);
    assert_eq!(msgs[1]["content"], "How much notice to terminate?");
    assert_eq!(msgs[2]["content"], "Two months notice [1].");
    // The follow-up has no keyword of its own that matches; the previous
    // question was used for retrieval, so the lease passage was sent.
    assert!(msgs[3]["content"].as_str().unwrap().contains("lease.md"));
}
