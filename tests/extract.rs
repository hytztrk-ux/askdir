//! Extraction of every supported format, from fixtures built in the tests, and
//! end to end through `askdir index` + `askdir search`.

mod common;

use std::path::Path;

use askdir::chunk::BlockKind;
use askdir::extract::{extract, kind_for, Kind};
use common::*;

#[test]
fn pdf_text_layer_with_pages_and_paragraphs() {
    let pdf = make_pdf(&[
        &[
            "Lease agreement",
            "",
            "The tenant pays the rent",
            "on the first day of each month.",
        ],
        &[
            "Termination",
            "",
            "Either party may terminate with",
            "two months notice.",
        ],
    ]);
    let blocks = extract(Kind::Pdf, &pdf, Path::new("lease.pdf")).unwrap();
    let got: Vec<(Option<u32>, &str)> = blocks.iter().map(|b| (b.page, b.text.as_str())).collect();
    assert_eq!(
        got,
        [
            (Some(1), "Lease agreement"),
            (
                Some(1),
                "The tenant pays the rent on the first day of each month."
            ),
            (Some(2), "Termination"),
            (
                Some(2),
                "Either party may terminate with two months notice."
            ),
        ]
    );
}

#[test]
fn pdf_headings_are_recognised_by_font_size() {
    let pdf = make_pdf(&[&[
        "# Termination",
        "Either party may terminate with two months notice.",
        "Notice is given in writing.",
        "# Pets",
        "Small pets are allowed.",
    ]]);
    let blocks = extract(Kind::Pdf, &pdf, Path::new("lease.pdf")).unwrap();
    let got: Vec<(BlockKind, &str)> = blocks.iter().map(|b| (b.kind, b.text.as_str())).collect();
    assert_eq!(
        got,
        [
            (BlockKind::Heading(1), "Termination"),
            (
                BlockKind::Text,
                "Either party may terminate with two months notice. Notice is given in writing."
            ),
            (BlockKind::Heading(1), "Pets"),
            (BlockKind::Text, "Small pets are allowed."),
        ]
    );
}

#[test]
fn pdf_without_text_layer_gives_no_blocks() {
    let blocks = extract(Kind::Pdf, &make_textless_pdf(), Path::new("scan.pdf")).unwrap();
    assert!(blocks.is_empty());
}

#[test]
fn docx_headings_and_paragraphs() {
    let docx = make_docx(&[
        (Some("Heading1"), "Kullanım Kılavuzu"),
        (None, "Cihazı ilk kez çalıştırmadan önce filtreyi takın."),
        (Some("Heading2"), "Temizlik"),
        (None, "Filtreyi haftada bir & ılık suyla yıkayın."),
    ]);
    let blocks = extract(Kind::Docx, &docx, Path::new("kilavuz.docx")).unwrap();
    let kinds: Vec<BlockKind> = blocks.iter().map(|b| b.kind).collect();
    assert_eq!(
        kinds,
        [
            BlockKind::Heading(1),
            BlockKind::Text,
            BlockKind::Heading(2),
            BlockKind::Text
        ]
    );
    assert_eq!(blocks[3].text, "Filtreyi haftada bir & ılık suyla yıkayın.");
    assert_eq!(blocks[3].line_start, Some(4));
}

#[test]
fn every_format_is_indexed_and_searchable() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("docs");
    write(
        &dir,
        "notes.txt",
        "The word aardvark appears in the text file.\n",
    );
    write(
        &dir,
        "guide.md",
        "# Guide\n\nThe word bumblebee appears in Markdown.\n",
    );
    write(
        &dir,
        "src/main.rs",
        "fn main() {\n    // chinchilla lives in source code\n}\n",
    );
    write(&dir, "page.html", "<html><body><h1>Page</h1><p>The word dromedary is in HTML.</p><script>var eel=1;</script></body></html>");
    write(
        &dir,
        "report.pdf",
        make_pdf(&[&["Cover"], &["The word flamingo is on page two."]]),
    );
    write(
        &dir,
        "letter.docx",
        make_docx(&[(None, "The word gazelle is in a DOCX file.")]),
    );
    write(&dir, "table.csv", "animal,habitat\nhedgehog,garden\n");
    write(
        &dir,
        "eski.txt",
        b"Windows-1254 metin: \xDEi\xFEli'de ya\xFEayan iguana.\n",
    );
    write(&dir, "photo.jpg", [0xFFu8, 0xD8, 0xFF, 0xE0]);

    let out = askdir(home.path()).arg("index").arg(&dir).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("8 new"), "{}", stdout(&out));

    for (word, file, loc) in [
        ("aardvark", "notes.txt", "L1"),
        ("bumblebee", "guide.md", "L3"),
        ("chinchilla", "src/main.rs", "L1-3"),
        ("dromedary", "page.html", "L1"),
        ("flamingo", "report.pdf", "p. 1-2"),
        ("gazelle", "letter.docx", "¶ 1"),
        ("hedgehog", "table.csv", "L2"),
        ("şişli", "eski.txt", "L1"),
    ] {
        let out = askdir(home.path())
            .args(["search", word, "--json"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "{word}: {}", stderr(&out));
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let first = &v["results"][0];
        assert_eq!(first["path"], file, "{word}");
        assert_eq!(first["location"], loc, "{word}");
    }
    // Script contents and unsupported files are not indexed.
    let out = askdir(home.path())
        .args(["search", "eel"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    // CSV rows carry their column names.
    let out = askdir(home.path())
        .args(["search", "garden", "--json"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v["results"][0]["text"],
        "animal: hedgehog | habitat: garden"
    );
}

#[test]
fn kind_detection_matches_documentation() {
    for (name, kind) in [
        ("a.txt", Some(Kind::Text)),
        ("a.MD", Some(Kind::Markdown)),
        ("a.htm", Some(Kind::Html)),
        ("a.py", Some(Kind::Code)),
        ("a.pdf", Some(Kind::Pdf)),
        ("a.docx", Some(Kind::Docx)),
        ("a.doc", None),
        ("a.csv", Some(Kind::Csv)),
        ("a.png", None),
    ] {
        assert_eq!(kind_for(Path::new(name)), kind, "{name}");
    }
}
