//! Ranking sanity on small English and Turkish corpora, keyword search only.

mod common;

use askdir::config::Config;
use askdir::indexer::{self, Options};
use askdir::search;
use askdir::store::Store;
use common::write;

fn corpus() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "contracts/lease-agreement.md",
        "# Residential lease agreement\n\n\
         ## Rent\n\nThe tenant pays a monthly rent of 1,200 EUR on the first working day of each month.\n\n\
         ## Deposit\n\nA security deposit of two months' rent is paid before moving in. \
         The landlord returns the deposit within 30 days after the tenant moves out.\n\n\
         ## Termination\n\nEither party may terminate this agreement with two months' written notice. \
         Notice must be sent by registered letter.\n",
    );
    write(
        root,
        "manuals/dishwasher.md",
        "# Dishwasher DW-500 manual\n\n## Cleaning the filter\n\n\
         Remove the filter at the bottom of the tub and rinse it under running water once a week.\n\n\
         ## Error codes\n\nE24: the water does not drain. Check the drain hose for kinks.\n\
         E15: a leak was detected. Switch off the machine and call service.\n",
    );
    write(
        root,
        "notes/2026-q3-planning.txt",
        "Quarterly planning meeting, September 2026.\n\n\
         The hiring budget for Q4 is approved: two engineers and one designer.\n\n\
         Office move to the new building is postponed to January.\n",
    );
    write(
        root,
        "sozlesmeler/kira-sozlesmesi.md",
        "# KİRA SÖZLEŞMESİ\n\n## Kira bedeli\n\nKiracı aylık 25.000 TL kira bedelini her ayın beşinci gününe kadar öder.\n\n\
         ## Depozito\n\nKiracı, taşınmadan önce iki aylık kira tutarında depozito öder. \
         Ev sahibi depozitoyu tahliyeden sonra 30 gün içinde iade eder.\n\n\
         ## Fesih\n\nTaraflar sözleşmeyi iki ay önceden yazılı bildirimde bulunarak feshedebilir.\n",
    );
    write(
        root,
        "kilavuzlar/bulasik-makinesi.md",
        "# Bulaşık makinesi kullanım kılavuzu\n\n## Filtre temizliği\n\n\
         Filtreyi haftada bir çıkarın ve ılık suyun altında yıkayın.\n\n\
         ## Hata kodları\n\nE24: Su boşalmıyor. Tahliye hortumunu kontrol edin.\n",
    );
    write(
        root,
        "notlar/toplanti.txt",
        "IŞIK ARGE TOPLANTISI — İSTANBUL OFİSİ\n\n\
         Dördüncü çeyrek işe alım bütçesi onaylandı: iki mühendis ve bir tasarımcı.\n\n\
         Izmir şubesinin açılışı ertelendi.\n",
    );
    let store = Store::open(&root.join(".askdir.db")).unwrap();
    indexer::run(
        &store,
        root,
        &Config::default(),
        Options {
            rebuild: false,
            embed: false,
            allow_remote: false,
            skip: vec![],
            progress: None,
        },
    )
    .unwrap();
    (dir, store)
}

fn top(store: &Store, query: &str) -> (String, Option<String>) {
    let out = search::search(store, query, 5, None, 0.0).unwrap();
    let hit = out
        .hits
        .first()
        .unwrap_or_else(|| panic!("no results for {query:?}"));
    (hit.passage.path.clone(), hit.passage.heading.clone())
}

#[test]
fn english_queries_find_the_right_section() {
    let (_d, store) = corpus();
    let cases = [
        (
            "How much notice do I need to terminate the lease?",
            "contracts/lease-agreement.md",
            "Termination",
        ),
        (
            "when is the deposit returned",
            "contracts/lease-agreement.md",
            "Deposit",
        ),
        (
            "how do I clean the dishwasher filter",
            "manuals/dishwasher.md",
            "Cleaning the filter",
        ),
        ("error code E15", "manuals/dishwasher.md", "Error codes"),
        ("E24 drain hose", "manuals/dishwasher.md", "Error codes"),
        ("hiring budget", "notes/2026-q3-planning.txt", ""),
    ];
    for (q, path, heading) in cases {
        let (p, h) = top(&store, q);
        assert_eq!(p, path, "{q}");
        assert!(h.unwrap_or_default().ends_with(heading), "{q}");
    }
}

#[test]
fn turkish_queries_fold_case_and_diacritics() {
    let (_d, store) = corpus();
    let cases = [
        // Upper case in the document, lower case in the query and vice versa.
        (
            "kira sözleşmesi fesih",
            "sozlesmeler/kira-sozlesmesi.md",
            "Fesih",
        ),
        ("FESİH", "sozlesmeler/kira-sozlesmesi.md", "Fesih"),
        // Typed without Turkish letters.
        (
            "kiraci depozito iade",
            "sozlesmeler/kira-sozlesmesi.md",
            "Depozito",
        ),
        (
            "filtre temizligi",
            "kilavuzlar/bulasik-makinesi.md",
            "Filtre temizliği",
        ),
        // İ / I / ı / i in every combination.
        ("istanbul ofisi", "notlar/toplanti.txt", ""),
        ("ISTANBUL", "notlar/toplanti.txt", ""),
        ("ışık", "notlar/toplanti.txt", ""),
        ("İzmir", "notlar/toplanti.txt", ""),
        // A root form finds inflected forms (depozito -> depozitoyu, bütçe -> bütçesi).
        ("işe alım bütçe", "notlar/toplanti.txt", ""),
    ];
    for (q, path, heading) in cases {
        let (p, h) = top(&store, q);
        assert_eq!(p, path, "{q}");
        assert!(h.unwrap_or_default().ends_with(heading), "{q}");
    }
}

#[test]
fn queries_in_one_language_do_not_drift_to_the_other() {
    let (_d, store) = corpus();
    let out = search::search(&store, "terminate the agreement", 10, None, 0.0).unwrap();
    assert!(out
        .hits
        .iter()
        .all(|h| h.passage.path.starts_with("contracts/")));
    let out = search::search(&store, "sözleşmeyi feshetmek", 10, None, 0.0).unwrap();
    assert!(out
        .hits
        .iter()
        .all(|h| h.passage.path.starts_with("sozlesmeler/")));
}

#[test]
fn unrelated_queries_return_nothing() {
    let (_d, store) = corpus();
    assert!(
        search::search(&store, "quantum chromodynamics", 5, None, 0.0)
            .unwrap()
            .hits
            .is_empty()
    );
    // Only stopwords: still a valid query, nothing breaks.
    let _ = search::search(&store, "the of and", 5, None, 0.0).unwrap();
    // FTS syntax characters are treated as plain text.
    let _ = search::search(&store, "\"NEAR(x\" OR * -", 5, None, 0.0).unwrap();
}

#[test]
fn paraphrases_are_missed_without_embeddings() {
    // Documented limitation: keyword search does not know that "cancel"
    // means "terminate".
    let (_d, store) = corpus();
    let out = search::search(&store, "cancel", 5, None, 0.0).unwrap();
    assert!(out.hits.is_empty());
}
