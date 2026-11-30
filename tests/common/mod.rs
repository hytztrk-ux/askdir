//! Helpers for the integration tests: running the binary, generating PDF and
//! DOCX fixtures, and a small HTTP server that imitates model servers.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The askdir binary with an environment that does not depend on the
/// machine: no global config, English, no colors.
pub fn askdir(home: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_askdir"));
    c.env_remove("ASKDIR_INDEX")
        .env_remove("ASKDIR_CONFIG")
        .env_remove("LC_ALL")
        .env_remove("LC_MESSAGES")
        .env("LANG", "en_US.UTF-8")
        .env("NO_COLOR", "1")
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env("HOME", home)
        .env("APPDATA", home.join("appdata"));
    c
}

pub fn stdout(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn stderr(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

pub fn write(dir: &Path, rel: &str, contents: impl AsRef<[u8]>) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, contents).unwrap();
}

/// A PDF with one page per entry; each page is a list of lines written with
/// Helvetica. An empty line leaves a larger gap (a new paragraph); a line
/// starting with "# " is set in a larger size, like a heading.
pub fn make_pdf(pages: &[&[&str]]) -> Vec<u8> {
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Document, Object, Stream};

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    let mut kids = Vec::new();
    for lines in pages {
        let mut ops = vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![72.into(), 760.into()]),
        ];
        let mut gap = 0;
        for line in *lines {
            if line.is_empty() {
                gap += 14;
                continue;
            }
            ops.push(Operation::new("Td", vec![0.into(), (-14 - gap).into()]));
            if let Some(title) = line.strip_prefix("# ") {
                ops.push(Operation::new("Tf", vec!["F1".into(), 18.into()]));
                ops.push(Operation::new("Tj", vec![Object::string_literal(title)]));
                ops.push(Operation::new("Tf", vec!["F1".into(), 12.into()]));
            } else {
                ops.push(Operation::new("Tj", vec![Object::string_literal(*line)]));
            }
            gap = 0;
        }
        ops.push(Operation::new("ET", vec![]));
        let content = Content { operations: ops };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
        });
        kids.push(page_id.into());
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => count,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

/// A PDF page that only draws a rectangle: what a scanned page looks like
/// to a text extractor (no text layer).
pub fn make_textless_pdf() -> Vec<u8> {
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Document, Object, Stream};

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let content = Content {
        operations: vec![
            Operation::new("re", vec![10.into(), 10.into(), 100.into(), 100.into()]),
            Operation::new("f", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => content_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

/// A minimal DOCX: each entry is (style id, text). Style ids like
/// "Heading1" make headings.
pub fn make_docx(paragraphs: &[(Option<&str>, &str)]) -> Vec<u8> {
    use zip::write::SimpleFileOptions;
    let mut body = String::new();
    for (style, text) in paragraphs {
        body.push_str("<w:p>");
        if let Some(s) = style {
            body.push_str(&format!("<w:pPr><w:pStyle w:val=\"{s}\"/></w:pPr>"));
        }
        let escaped = text.replace('&', "&amp;").replace('<', "&lt;");
        body.push_str(&format!(
            "<w:r><w:t xml:space=\"preserve\">{escaped}</w:t></w:r></w:p>"
        ));
    }
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
         <w:body>{body}</w:body></w:document>"
    );
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file("[Content_Types].xml", opts).unwrap();
        zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#).unwrap();
        zip.start_file("word/document.xml", opts).unwrap();
        zip.write_all(document.as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    buf.into_inner()
}

// ---------------------------------------------------------------------------
// Mock HTTP server

#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub body: String,
}

impl Request {
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).unwrap()
    }
}

pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    /// Written one after another with a flush in between.
    pub chunks: Vec<String>,
    /// Called before each chunk after the first; lets a test hold the
    /// stream until it has seen the earlier chunks arrive.
    pub gate: Option<Arc<dyn Fn(usize) + Send + Sync>>,
}

impl Response {
    pub fn json(v: serde_json::Value) -> Self {
        Response {
            status: 200,
            content_type: "application/json",
            chunks: vec![v.to_string()],
            gate: None,
        }
    }

    pub fn stream(content_type: &'static str, chunks: Vec<String>) -> Self {
        Response {
            status: 200,
            content_type,
            chunks,
            gate: None,
        }
    }
}

type Handler = dyn Fn(&Request) -> Response + Send + Sync;

pub struct MockServer {
    pub url: String,
    pub requests: Arc<Mutex<Vec<Request>>>,
}

impl MockServer {
    pub fn start(handler: impl Fn(&Request) -> Response + Send + Sync + 'static) -> MockServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let reqs = requests.clone();
        let handler: Arc<Handler> = Arc::new(handler);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let handler = handler.clone();
                let reqs = reqs.clone();
                std::thread::spawn(move || serve(stream, &*handler, &reqs));
            }
        });
        MockServer { url, requests }
    }

    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }
}

fn serve(stream: TcpStream, handler: &Handler, reqs: &Mutex<Vec<Request>>) {
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    if reader.read_line(&mut first).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    let mut len = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                len = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).ok();
    let req = Request {
        method,
        path,
        body: String::from_utf8_lossy(&body).into_owned(),
    };
    reqs.lock().unwrap().push(req.clone());
    let resp = handler(&req);
    let mut out = stream;
    let head = format!(
        "HTTP/1.1 {} X\r\nContent-Type: {}\r\nConnection: close\r\n\r\n",
        resp.status, resp.content_type
    );
    if out.write_all(head.as_bytes()).is_err() {
        return;
    }
    for (i, chunk) in resp.chunks.iter().enumerate() {
        if i > 0 {
            if let Some(g) = &resp.gate {
                g(i);
            }
        }
        if out.write_all(chunk.as_bytes()).is_err() {
            return;
        }
        out.flush().ok();
    }
}

/// Ollama-style NDJSON stream for the given answer pieces.
pub fn ollama_stream(pieces: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = pieces
        .iter()
        .map(|p| {
            format!(
                "{}\n",
                serde_json::json!({"model": "mock", "message": {"role": "assistant", "content": p}, "done": false})
            )
        })
        .collect();
    out.push(format!(
        "{}\n",
        serde_json::json!({"model": "mock", "message": {"role": "assistant", "content": ""}, "done": true})
    ));
    out
}

/// OpenAI-style server-sent events for the given answer pieces.
pub fn openai_stream(pieces: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = pieces
        .iter()
        .map(|p| {
            format!(
                "data: {}\n\n",
                serde_json::json!({"choices": [{"index": 0, "delta": {"content": p}}]})
            )
        })
        .collect();
    out.push("data: [DONE]\n\n".to_string());
    out
}

/// A tiny "embedding model": each dimension is a topic, and words count
/// towards their topic. Different words for the same thing ("cancel",
/// "terminate") land in the same dimension, which is what a real embedding
/// model does far better.
pub fn mock_embed(text: &str) -> Vec<f32> {
    const TOPICS: &[&[&str]] = &[
        &[
            "terminate",
            "termination",
            "cancel",
            "cancelling",
            "end",
            "lease",
            "agreement",
            "tenant",
            "contract",
            "notice",
            "landlord",
        ],
        &[
            "dishwasher",
            "filter",
            "clean",
            "cleaned",
            "cleaning",
            "rinse",
        ],
        &["budget", "quarterly", "money", "spending", "costs"],
        &["kira", "kiraci", "sozlesme", "fesih", "feshetmek", "iptal"],
    ];
    let mut v = vec![0.0f32; TOPICS.len() + 1];
    v[TOPICS.len()] = 0.05;
    for word in askdir::normalize::tokens(text) {
        for (i, topic) in TOPICS.iter().enumerate() {
            if topic.iter().any(|w| word.folded.starts_with(w)) {
                v[i] += 1.0;
            }
        }
    }
    v
}
