//! English and Turkish texts for the command-line output.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Tr,
}

impl Lang {
    /// Turkish for locales such as `tr_TR.UTF-8` or `tr-TR`, else English.
    pub fn from_locale(locale: &str) -> Lang {
        let l = locale.to_ascii_lowercase();
        if l == "tr" || l.starts_with("tr_") || l.starts_with("tr-") || l.starts_with("tr.") {
            Lang::Tr
        } else {
            Lang::En
        }
    }

    pub fn texts(self) -> &'static Texts {
        match self {
            Lang::En => &EN,
            Lang::Tr => &TR,
        }
    }
}

/// Replaces each `{}` in `template` with the next argument.
pub fn fill(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut args = args.iter();
    let mut rest = template;
    while let Some(i) = rest.find("{}") {
        out.push_str(&rest[..i]);
        match args.next() {
            Some(a) => out.push_str(&a.to_string()),
            None => out.push_str("{}"),
        }
        rest = &rest[i + 2..];
    }
    out.push_str(rest);
    out
}

macro_rules! texts {
    ($($name:ident: $en:expr, $tr:expr;)*) => {
        pub struct Texts { $(pub $name: &'static str,)* }
        pub const EN: Texts = Texts { $($name: $en,)* };
        pub const TR: Texts = Texts { $($name: $tr,)* };
    };
}

texts! {
    error: "error", "hata";
    and_more: "... and {} more", "... ve {} tane daha";

    err_no_index:
        "no index found in {} or its parents; run `askdir index` in the folder first",
        "{} veya üst klasörlerinde dizin bulunamadı; önce klasörde `askdir index` çalıştırın";
    err_exists: "{} already exists (use --force to overwrite)", "{} zaten var (üzerine yazmak için --force)";
    err_no_home: "cannot find the user config folder", "kullanıcı yapılandırma klasörü bulunamadı";
    err_no_chat_model:
        "no chat model configured; set `model` under [chat] in askdir.toml (see `askdir init`) or pass --model",
        "sohbet modeli ayarlanmamış; askdir.toml içinde [chat] altında `model` değerini girin (bkz. `askdir init`) ya da --model verin";
    err_remote:
        "{} is not on this machine (host {}). askdir only sends your documents to servers on this computer unless you set allow_remote = true under [network]",
        "{} bu makinede değil (sunucu {}). askdir, [network] altında allow_remote = true ayarlanmadıkça belgelerinizi yalnızca bu bilgisayardaki sunuculara gönderir";
    err_unreachable:
        "cannot reach {} ({}). Is the model server running?",
        "{} adresine ulaşılamıyor ({}). Model sunucusu çalışıyor mu?";

    init_wrote: "Wrote {}", "{} yazıldı";
    init_next:
        "Edit it to point at your local model, then run `askdir index`.",
        "Yerel modelinizi gösterecek şekilde düzenleyin, sonra `askdir index` çalıştırın.";

    index_progress: "Indexing {}/{} files", "Dizinleniyor: {}/{} dosya";
    index_done: "Indexed {} in {} s", "{} dizinlendi ({} sn)";
    index_rebuilt: "The index was rebuilt from scratch.", "Dizin baştan oluşturuldu.";
    index_counts:
        "{} new, {} changed, {} unchanged, {} removed; {} passages added",
        "{} yeni, {} değişen, {} aynı, {} silinen; {} pasaj eklendi";
    index_no_text:
        "{} file(s) without extractable text (scanned PDFs need OCR, which askdir does not do):",
        "{} dosyada çıkarılabilir metin yok (taranmış PDF'ler OCR gerektirir, askdir bunu yapmaz):";
    index_failed: "{} file(s) could not be read:", "{} dosya okunamadı:";
    index_too_large: "{} file(s) over the {} MiB limit skipped:", "{} dosya {} MiB sınırını aştığı için atlandı:";
    index_embedded: "Embeddings: {} passage(s) embedded with {}", "Gömme vektörleri: {} pasaj {} ile işlendi";
    index_embed_failed:
        "warning: embeddings stopped: {}. Keyword search still works; run `askdir index` again to continue.",
        "uyarı: gömme vektörleri durdu: {}. Anahtar kelime araması çalışmaya devam eder; sürdürmek için `askdir index` komutunu yeniden çalıştırın.";
    index_file: "Index: {} ({})", "Dizin: {} ({})";
    watch_start:
        "Watching for changes every {} s. Press Ctrl-C to stop.",
        "Değişiklikler {} sn'de bir kontrol ediliyor. Durdurmak için Ctrl-C.";

    search_none: "No passages match \"{}\".", "\"{}\" ile eşleşen pasaj yok.";
    search_summary: "{} result(s), {}", "{} sonuç, {}";
    search_vector_failed:
        "warning: vector search unavailable, using keywords only: {}",
        "uyarı: vektör araması kullanılamıyor, yalnızca anahtar kelimeler kullanılıyor: {}";
    mode_keyword: "keyword search", "anahtar kelime araması";
    mode_hybrid: "hybrid search (keywords + embeddings)", "karma arama (anahtar kelime + gömme vektörleri)";

    ask_asking: "Asking {} with {} passage(s)...", "{} modeline {} pasajla soruluyor...";
    ask_no_passages:
        "No passages in the index match the question, so nothing was sent to the model.",
        "Dizindeki hiçbir pasaj soruyla eşleşmedi, bu yüzden modele bir şey gönderilmedi.";
    ask_not_found:
        "The indexed documents do not seem to contain the answer.",
        "Dizinlenen belgelerde bu sorunun cevabı yok gibi görünüyor.";
    ask_sources: "Sources", "Kaynaklar";
    ask_passages_given: "Passages given to the model", "Modele verilen pasajlar";

    chat_intro:
        "Chatting about {} with {}. Empty line or /quit to leave, /sources for the last passages, /clear to forget the conversation.",
        "{} hakkında {} ile sohbet. Çıkmak için boş satır veya /quit, son pasajlar için /sources, konuşmayı unutmak için /clear.";
    chat_cleared: "Conversation cleared.", "Konuşma temizlendi.";

    st_folder: "Folder", "Klasör";
    st_index: "Index", "Dizin";
    st_config: "Config", "Yapılandırma";
    st_defaults: "none (built-in defaults)", "yok (yerleşik varsayılanlar)";
    st_files: "Files", "Dosyalar";
    st_files_value: "{} ({} without text)", "{} ({} tanesinde metin yok)";
    st_passages: "Passages", "Pasajlar";
    st_embeddings: "Embeddings", "Gömmeler";
    st_embeddings_value: "{} of {} passages ({})", "{}/{} pasaj ({})";
    st_embeddings_off: "not configured (keyword search only)", "ayarlanmamış (yalnızca anahtar kelime araması)";
    st_chat: "Chat", "Sohbet";
    st_chat_value: "{} via {} at {}", "{} ({}, {})";
    st_chat_off: "not configured (search works, ask does not)", "ayarlanmamış (arama çalışır, soru sorma çalışmaz)";
    st_last: "Last index", "Son dizinleme";
    st_changes: "Changes", "Değişiklikler";
    st_up_to_date: "up to date", "güncel";
    st_stale:
        "{} new, {} modified, {} deleted since the last run; run `askdir index`",
        "son çalıştırmadan beri {} yeni, {} değişmiş, {} silinmiş; `askdir index` çalıştırın";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_replaces_in_order() {
        assert_eq!(fill("{} of {}", &[&1, &"two"]), "1 of two");
        assert_eq!(fill("{} {}", &[&1]), "1 {}");
    }

    #[test]
    fn locale_detection() {
        assert_eq!(Lang::from_locale("tr_TR.UTF-8"), Lang::Tr);
        assert_eq!(Lang::from_locale("tr-TR"), Lang::Tr);
        assert_eq!(Lang::from_locale("en_US.UTF-8"), Lang::En);
        assert_eq!(Lang::from_locale("C"), Lang::En);
        assert_eq!(Lang::from_locale("trk"), Lang::En);
    }

    #[test]
    fn placeholders_match_between_languages() {
        // Every text must take the same number of arguments in both languages.
        let count = |s: &str| s.matches("{}").count();
        macro_rules! check {
            ($($f:ident),*) => { $( assert_eq!(count(EN.$f), count(TR.$f), stringify!($f)); )* };
        }
        check!(
            and_more,
            err_no_index,
            err_exists,
            err_remote,
            err_unreachable,
            init_wrote,
            index_progress,
            index_done,
            index_counts,
            index_no_text,
            index_failed,
            index_too_large,
            index_embedded,
            index_embed_failed,
            index_file,
            watch_start,
            search_none,
            search_summary,
            search_vector_failed,
            ask_asking,
            chat_intro,
            st_files_value,
            st_embeddings_value,
            st_chat_value,
            st_stale
        );
    }
}
