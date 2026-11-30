# askdir başvuru belgesi

[English](reference.md) | **Türkçe** · [README'ye dön](../README.tr.md)

- [Komutlar](#komutlar)
- [Çıkış kodları](#çıkış-kodları)
- [askdir neyi nerede arar](#askdir-neyi-nerede-arar)
- [Yapılandırma başvurusu](#yapılandırma-başvurusu)
- [Desteklenen biçimler](#desteklenen-biçimler)
- [Arama nasıl çalışır](#arama-nasıl-çalışır)
- [Cevaplar nasıl üretilir](#cevaplar-nasıl-üretilir)
- [Neden yalnızca yerel model sunucuları](#neden-yalnızca-yerel-model-sunucuları)
- [Yerel bir model kurmak](#yerel-bir-model-kurmak)
- [JSON çıktısı](#json-çıktısı)
- [Dizin dosyası](#dizin-dosyası)

## Komutlar

| Komut | Ne yapar |
|---|---|
| `askdir init [--global] [--force]` | Klasöre açıklamalı bir `askdir.toml` yazar (`--global` ile kullanıcıya özel yapılandırmayı, `--config` ile verilen yolu). |
| `askdir index [KLASÖR] [--rebuild] [--no-embed]` | `KLASÖR`ü (varsayılan: geçerli dizin) `KLASÖR/.askdir.db` dosyasına dizinler ya da var olan dizini günceller. `--rebuild` baştan başlar; `--no-embed`, ayarlanmış olsalar bile gömme vektörlerini atlar. |
| `askdir search SORGU... [-n N] [--keyword-only] [--json]` | En iyi pasajları dosya, konum, başlık ve vurgulu bir alıntıyla yazdırır. Model gerekmez. `--keyword-only` ayarlı gömme vektörlerini yok sayar. |
| `askdir ask SORU... [-m MODEL] [-k N] [--json]` | `N` pasaj bulur (varsayılan `chat.passages`, 6), bunları soruyla birlikte yerel sohbet modeline gönderir, cevabı akıtarak yazdırır ve gösterilen kaynakları listeler. `--json` ile cevap akıtılmaz. |
| `askdir chat [-m MODEL] [-k N]` | Standart girdiden her satırda bir soru okur ve her birini `ask` gibi cevaplar. Devam soruları önceki soru ve cevapları görür. `/sources` son pasajları listeler, `/clear` konuşmayı unutur, boş satır ya da `/quit` oturumu bitirir. |
| `askdir status [--json]` | Klasörü, dizin dosyasını ve boyutunu, kullanılan yapılandırmayı, dosya ve pasaj sayılarını, gömme vektörü kapsamını, sohbet modelini, son çalıştırmanın zamanını ve o zamandan beri kaç dosyanın yeni, değişmiş ya da silinmiş olduğunu gösterir. |
| `askdir watch [KLASÖR] [--interval SANİYE]` | Bir kez dizinler, sonra Ctrl-C ile durdurulana kadar klasörü her `SANİYE`de (varsayılan 10) kontrol eder ve değişenleri yeniden dizinler. |

Komuttan önce ya da sonra verilebilen genel seçenekler:

| Seçenek | Açıklama |
|---|---|
| `-C, --dir KLASÖR` | Dizini geçerli dizin yerine `KLASÖR`de aramaya başla. |
| `--index DOSYA` | Bu dizin dosyasını kullan (ayrıca `ASKDIR_INDEX`). `askdir index` ile dizin klasörün dışında durabilir; bu durumda klasör dizine kaydedilir. |
| `-c, --config DOSYA` | Bu yapılandırma dosyasını kullan (ayrıca `ASKDIR_CONFIG`). |
| `--lang en\|tr` | Çıktının dili. Varsayılan: yapılandırmadaki `language`, yoksa `LC_ALL`, `LC_MESSAGES` ya da `LANG`, o da yoksa sistem dili. |
| `--color auto\|always\|never` | Çıktıda renkler. `auto`, `NO_COLOR` ayarlı değilse terminalde renk kullanır. Renk yokken alıntılardaki eşleşen kelimeler `[köşeli parantez]` içinde gösterilir. |

Her komutun `--help` seçeneği vardır.

## Çıkış kodları

| Kod | Anlamı |
|---|---|
| `0` | Başarılı. |
| `1` | Bir şey bulunamadı: `search` sonuç vermedi ya da `ask` eşleşen pasaj bulamadı veya model belgelerde cevabın olmadığını söyledi. |
| `2` | Kullanım, yapılandırma ya da dizin hatası (hatalı seçenek, geçersiz yapılandırma, dizin bulunamadı, okunamayan dosya). |
| `3` | Bir model sunucusu başarısız oldu: ulaşılamadı, hata döndü, kullanılamaz bir şey gönderdi ya da bu makinede değil ve uzak sunuculara izin verilmiyor. |

`askdir index`, gömme vektörleri hesaplanamasa bile `0` ile çıkar; bir uyarı
yazdırır, anahtar kelime dizini eksiksizdir ve bir sonraki çalıştırma gömme
işlemine kaldığı yerden devam eder. `askdir status --json`, kaç pasajın
henüz vektörü olmadığını gösterir.

## askdir neyi nerede arar

**Dizin.** `askdir index`, `.askdir.db` dosyasını dizinlediği klasörün
köküne yazar. Diğer tüm komutlar `.askdir.db` dosyasını önce geçerli dizinde
(ya da `--dir`), sonra sırayla üst dizinlerde arar; git'in deposunu bulması
gibi. Böylece `askdir search` herhangi bir alt klasörden çalışır. `--index`
bunu geçersiz kılar.

**Yapılandırma**, ilk bulunan geçerlidir:

1. `--config DOSYA` ya da `ASKDIR_CONFIG`,
2. dizinlenen klasörün kökündeki `askdir.toml`,
3. kullanıcıya özel dosya: `$XDG_CONFIG_HOME/askdir/askdir.toml`, yoksa
   `~/.config/askdir/askdir.toml`; Windows'ta `%APPDATA%\askdir\askdir.toml`,
4. yerleşik varsayılanlar (yalnızca anahtar kelime araması, sohbet modeli yok).

Tüm klasörleriniz aynı yerel modelleri kullanıyorsa kullanıcıya özel dosya
işinizi kolaylaştırır.

**Hiçbir zaman dizinlenmeyenler:** `.askdir.db`'nin kendisi, kökteki
`askdir.toml` ve `.askdirignore`, açıkça verilen yapılandırma dosyası, gizli
dosya ve klasörler (`include_hidden = true` değilse), klasördeki ya da alt
klasörlerindeki `.gitignore`, `.ignore` veya `.askdirignore` dosyalarıyla
eşleşen her şey (git'in kurulu olması ya da klasörün bir depo olması
gerekmez), `exclude` ile eşleşen her şey, `max_file_mb` sınırını aşan
dosyalar ve desteklenmeyen türdeki dosyalar.

## Yapılandırma başvurusu

Eksiksiz, açıklamalı bir örnek [`askdir.example.toml`](../askdir.example.toml)
dosyasındadır. `askdir init` aynı dosyayı yazar. Bilinmeyen anahtarlar
reddedilir, böylece yazım hataları yakalanır; geçersiz değerler topluca
bildirilir.

### En üst düzey

| Anahtar | Varsayılan | Açıklama |
|---|---|---|
| `language` | `"auto"` | `"en"`, `"tr"` ya da `"auto"`. |

### `[index]`

| Anahtar | Varsayılan | Açıklama |
|---|---|---|
| `max_file_mb` | `25` | Bundan büyük dosyalar (MiB) atlanır ve listelenir. |
| `include_hidden` | `false` | Gizli dosya ve klasörleri de dizinle (adı nokta ile başlayanlar ya da Windows'ta gizli özniteliği olanlar). |
| `follow_symlinks` | `false` | Sembolik bağlantıları izle. |
| `exclude` | `[]` | `.gitignore` sözdiziminde ek desenler, ör. `["node_modules/", "*.min.js", "arsiv/2019/"]`. |
| `chunk_chars` | `1000` | Karakter cinsinden en büyük pasaj boyutu (en az 200). |
| `overlap_chars` | `150` | Bir pasajın ne kadarının bir sonrakinin başında tekrarlanacağı (en fazla `chunk_chars`'ın yarısı). |

`chunk_chars` ya da `overlap_chars` değiştirilirse bir sonraki `askdir index`
dizini baştan oluşturur; iki farklı biçimdeki pasajlar karıştırılmamalıdır.

### `[search]`

| Anahtar | Varsayılan | Açıklama |
|---|---|---|
| `limit` | `10` | `askdir search`'ün sonuç sayısı (`-n` ile değiştirilebilir). |
| `min_similarity` | `0.3` | Gömme vektörleriyle: kosinüs benzerliği bunun altındaki vektör eşleşmeleri yok sayılır; böylece belgelerde olmayan bir şeyi soran sorgu "en az alakasız" pasajları döndürmez. İyi değer gömme modeline bağlıdır; karma arama çok az şey buluyorsa düşürün. |

### `[chat]`

| Anahtar | Varsayılan | Açıklama |
|---|---|---|
| `api` | `"ollama"` | `"ollama"` (Ollama'nın kendi API'si) ya da `"openai"` (OpenAI uyumlu herhangi bir sunucu). |
| `url` | `"http://127.0.0.1:11434"` | Temel adres. `openai` için `/v1` kısmını da yazın, ör. `http://127.0.0.1:8080/v1`. |
| `model` | – | Sunucunun bildiği model adı. `ask` ve `chat` için gereklidir (ya da `--model` verin). |
| `passages` | `6` | Her soruyla gönderilen pasaj sayısı (`-k` ile değiştirilebilir). |
| `temperature` | `0.1` | Örnekleme sıcaklığı; düşük değerler modeli pasajlara yakın tutar. |
| `timeout_secs` | `300` | Cevabın bir sonraki parçası için ne kadar bekleneceği. |
| `api_key_env` | – | API anahtarını tutan ortam değişkeninin adı; `Authorization: Bearer ...` olarak gönderilir. API anahtarıyla başlatılmış sunucular için. |

### `[embeddings]` (isteğe bağlı)

| Anahtar | Varsayılan | Açıklama |
|---|---|---|
| `api` | `"ollama"` | `"ollama"` (`POST /api/embed`) ya da `"openai"` (`POST /embeddings`). |
| `url` | `"http://127.0.0.1:11434"` | Temel adres, `[chat]`'teki gibi. |
| `model` | – | Gömme modeli, ör. `nomic-embed-text`. Gereklidir. |
| `batch_size` | `16` | Dizinleme sırasında istek başına pasaj sayısı. |
| `timeout_secs` | `120` | Tek bir istek için süre sınırı. |
| `api_key_env` | – | `[chat]`'teki gibi. |

Bu bölüm varsa `askdir index`, metin dizini güncellendikten sonra bu model
için henüz vektörü olmayan her pasajın vektörünü hesaplar. Model
değiştirilirse bir sonraki çalıştırmada yeni vektörler hesaplanır ve
eskilerin yerini alır; o zamana kadar arama yalnızca ayarlı modelin
vektörlerini kullanır. Her pasaj; yolu, başlığı
ve metninin ilk 2000 karakteriyle gömülür.

### `[network]`

| Anahtar | Varsayılan | Açıklama |
|---|---|---|
| `allow_remote` | `false` | Bu makinede olmayan `[chat]` ve `[embeddings]` adreslerine izin ver. Bkz. [aşağısı](#neden-yalnızca-yerel-model-sunucuları). |

## Desteklenen biçimler

| Biçim | Uzantılar | Gösterilen konum | Notlar |
|---|---|---|---|
| Düz metin | `txt`, `text`, `log`, `rst`, `org`, `adoc`, `tex`, `srt`, `vtt`, ... ve uzantısız `README`, `LICENSE`, `Makefile`, ... | satırlar (`L12-18`) | UTF-8, BOM'lu UTF-16; diğer her şey Windows-1254 (Türkçe; altı harf dışında Windows-1252 ile aynı) olarak okunur. |
| Markdown | `md`, `markdown`, `mdx`, ... | satırlar | `#` ve altı çizili başlıklar pasaj başlatır; çitli kod blokları bir arada kalır; YAML ön bilgisi tek blok olarak tutulur. |
| Kaynak kod ve yapılandırma | `rs`, `py`, `js`, `ts`, `go`, `java`, `c`, `cpp`, `cs`, `rb`, `php`, `sh`, `sql`, `toml`, `yaml`, `json`, `xml`, `css`, ... | satırlar | Boş satırlardan bölünür. |
| HTML | `html`, `htm`, `xhtml` | satırlar | Yalnızca görünen metin; `<title>` ve `h1`-`h6` başlık olur; `script`, `style` ve benzerleri atlanır; varlıklar (entity) çözülür. |
| PDF | `pdf` | sayfalar (`p. 3`) | Yalnızca metin katmanı, OCR yok. Satırlar ve paragraflar metin konumlarından çıkarılır; belirgin şekilde büyük yazılmış kısa satırlar başlık olur. Şifreli PDF'ler atlanır. |
| DOCX | `docx` | paragraflar (`¶ 12`) | Tablolar dahil, belge sırasıyla paragraflar; Word başlık stilleri (Türkçe "Başlık" dahil) ve anahat düzeyleri başlık olur. |
| CSV, TSV | `csv`, `tsv` | satırlar | İlk satır başlıktır. Her satır `sütun: değer | sütun: değer` haline gelir, böylece bir pasaj tek başına okunabilir. Ayırıcı (`,` `;` sekme `|`) ilk satırdan anlaşılır. |

Okunamayan bir dosya hatasıyla birlikte kaydedilir ve `askdir index`
tarafından listelenir, ama değişene kadar yeniden denenmez. Metin vermeyen
bir dosya (taranmış bir PDF) "çıkarılabilir metin yok" diye listelenir.

## Arama nasıl çalışır

1. **Eşitleme.** Dizinlenen metin ve sorgu aynı adımdan geçer: küçük harfe
   çevrilir, `I`/`İ`/`ı`/`i` hepsi `i` olur, aksanlar kaldırılır (`ş`→`s`,
   `ğ`→`g`, `é`→`e`, ...), `ß`→`ss`. "KİRA SÖZLEŞMESİ", "kira sozlesmesi" ve
   "Kira Sözleşmesi" arama için aynıdır. Gösterim için özgün metin saklanır.
2. **Sorgu terimleri.** Sorgu kelimelere ayrılır; sık kullanılan İngilizce ve
   Türkçe kelimeler ("the", "what", "ve", "için", "nedir", ...), geriye başka
   bir şey kalmıyorsa hariç, atılır.
3. **Eşleşme.** Herhangi bir terim eşleşebilir. Dört ya da daha fazla harfli
   terimler ön ek olarak da eşleşir; "contract", "contracts"ı, "sözleşme",
   "sözleşmesi"ni bulur. Daha kısa terimler tam eşleşmelidir.
4. **Sıralama.** SQLite FTS5, üç sütun üzerinde BM25 ile sıralar: pasaj
   metni, başlık yolu (iki kat ağırlıklı) ve dosya yolu. Terimlerin daha
   çoğuyla ve daha nadir olanlarıyla eşleşen pasajlar öne çıkar.
5. **Karma (gömme vektörleriyle).** Sorgu aynı modelle gömülür, saklanan her
   vektörle kosinüs benzerliği hesaplanır ve `min_similarity` altındaki
   vektörler atılır. Her sıralamanın ilk 50'si sıra birleştirmeyle
   harmanlanır: her pasaj, bulunduğu sıralamalar üzerinden
   `1 / (60 + sıra)` toplamını puan olarak alır. İkisinin de bulduğu bir
   pasaj en üste çıkar. Arama sırasında gömme sunucusuna ulaşılamazsa askdir
   uyarır ve yalnızca anahtar kelimeleri kullanır.
6. **Alıntılar.** En çok eşleşen kelimeyi içeren yaklaşık 240 karakterlik
   pencere gösterilir ve eşleşmeler özgün yazılışlarıyla vurgulanır.

## Cevaplar nasıl üretilir

`askdir ask`, yukarıdaki aramayla en iyi `passages` pasajı bulur ve sohbet
modeline iki mesaj gönderir. Sistem mesajı (modellerin çoğu İngilizce
talimatları en iyi izlediği için İngilizcedir; model soru hangi dildeyse o
dilde cevap verir):

```text
You answer questions about the user's own documents. You are given numbered passages taken from those documents.

Rules:
1. Answer only from the passages. Do not use outside knowledge, and do not guess.
2. After each statement, cite the passage numbers it comes from in square brackets, like [1] or [2][3].
3. If the passages do not contain the answer, reply with exactly NOT_IN_DOCUMENTS and nothing else.
4. If the passages answer only part of the question, answer that part and say what is missing.
5. Answer in the language of the question. Be concise.
```

Kullanıcı mesajı pasajları `[n] (yol, konum, başlık)` ve ardından metin
olarak listeler, sonra `Question: ...` gelir.

- Cevap geldikçe yazdırılır. askdir, cevabın `NOT_IN_DOCUMENTS` işareti olup
  olmadığı belli olana kadar ilk birkaç karakteri bekletir; işaretse onun
  yerine "Dizinlenen belgelerde bu sorunun cevabı yok gibi görünüyor."
  yazar, modele verilen pasajları listeler ve `1` ile çıkar.
- `[1]`, `[2][3]`, `[1, 4]` ve `[2-3]` gibi atıflar cevaptan okunur ve
  gösterilen pasajlar "Kaynaklar" altında listelenir. Cevap kullanılabilir
  bir atıf içermiyorsa gönderilen tüm pasajlar listelenir.
- Soruyla hiçbir pasaj eşleşmezse modele hiçbir şey gönderilmez.
- `askdir chat`'te bir devam sorusu için yapılan arama önceki soruyu da
  kullanır; böylece "peki depozito?" yine kira sözleşmesini bulur. Son altı
  soru ve cevap, pasajları olmadan, konuşma geçmişi olarak gönderilir.

Küçük bir model bu kurallara yine de uymayabilir. Listelenen kaynaklar kontrol
edebilmeniz için oradadır.

## Neden yalnızca yerel model sunucuları

askdir'in amacı belgelerinizin bilgisayarınızda kalmasıdır. Soru sormak
birkaç pasajın metnini model sunucusuna gönderir; gömme vektörlerini
hesaplamak klasördeki her pasajı gönderir. Ayarlanan adres başka bir
makineyi gösterseydi, yanlış yazılmış bir sunucu adı, bir yerden kopyalanmış
bir yapılandırma ya da bir bulut API'si sözleşmelerinizi veya notlarınızı
alabilirdi.

Bu yüzden askdir yalnızca `localhost`'u, `.localhost` ile biten adları,
`127.0.0.0/8`'i ve `::1`'i (`::ffff:127.0.0.1` biçiminde de) kabul eder. Bu
kontrol için sunucu adları çözülmez; böylece bir DNS cevabı trafiği başka
yere yönlendiremez. Diğer her şey, bağlantı kurulmadan önce `3` çıkış
koduyla reddedilir; şunu ayarlamadığınız sürece:

```toml
[network]
allow_remote = true
```

Bunu yalnızca dosyalarınız konusunda güvendiğiniz bir sunucu için yapın,
örneğin ev ağınızdaki kendi model sunucunuz için. Kontrol `[chat]` ve
`[embeddings]` için geçerlidir. askdir başka hiçbir ağ bağlantısı kurmaz.

## Yerel bir model kurmak

Aşağıdaki portlar, bu yazı yazılırken bu sunucuların varsayılanlarıdır;
farklıysa sunucunuzun belgelerine bakın. Yalnızca API biçimleri, sahte
sunuculara karşı test edildi (bkz. README'deki Sınırlamalar).

### Ollama

```sh
ollama pull llama3.1:8b          # bir sohbet modeli
ollama pull nomic-embed-text     # isteğe bağlı, karma arama için
```

```toml
[chat]
api = "ollama"
url = "http://127.0.0.1:11434"
model = "llama3.1:8b"

[embeddings]
api = "ollama"
url = "http://127.0.0.1:11434"
model = "nomic-embed-text"
```

### llama.cpp (`llama-server`)

Sunucuyu bir sohbet modeliyle başlatın (gömme vektörleri için de bir gömme
modeli ve `--embedding` ile ikinci bir sunucu):

```toml
[chat]
api = "openai"
url = "http://127.0.0.1:8080/v1"
model = "local"          # llama-server hangi modeli yüklediyse onu sunar
```

### LM Studio

LM Studio'da yerel sunucuyu başlatın, bir model yükleyin ve adını kullanın:

```toml
[chat]
api = "openai"
url = "http://127.0.0.1:1234/v1"
model = "lm-studio-da-gorunen-model-adi"
```

OpenAI uyumlu `/v1/chat/completions` (akış destekli) ve `/v1/embeddings` uç
noktaları olan diğer sunucular (vLLM, LocalAI, Ollama'nın `/v1`'i) aynı
şekilde çalışır. Bağlam penceresi büyük modeller daha fazla pasaj
(`passages`) alabilir.

## JSON çıktısı

README'deki örnek klasörde `askdir search --json "notice"` (anahtarlar
alfabetik sırayla yazdırılır; `text` burada kısaltıldı):

```json
{
  "mode": "keyword",
  "query": "notice",
  "results": [
    {
      "heading": "3. Termination",
      "highlights": [[68, 74]],
      "keyword_rank": 1,
      "kind": "pdf",
      "line_end": null,
      "line_start": null,
      "location": "p. 2",
      "page_end": 2,
      "page_start": 2,
      "path": "contracts/lease-agreement.pdf",
      "rank": 1,
      "score": 2.2674941494668377,
      "similarity": null,
      "snippet": "Either party may terminate this agreement with three months written notice, sent by registered letter or e-mail to the address in section 9. During the first year, the tenant may terminate only for job relocation.",
      "text": "Either party may terminate this agreement with three months written notice, sent ...",
      "vector_rank": null
    }
  ],
  "terms": ["notice"],
  "warning": null
}
```

`mode`, `keyword` ya da `hybrid`'dir. `score`, anahtar kelime kipinde BM25
puanının eksi işaretlisi, karma kipte birleştirilmiş puandır; ikisinde de
yüksek olan daha iyidir ama ikisi karşılaştırılamaz. `highlights`,
`snippet` içinde bayt değil karakter cinsinden `[başlangıç, bitiş)`
konumlarıdır. Vektör araması başarısız olduysa `warning` doludur.

`askdir ask --json "How much notice do I need to give?"`, model bitirdikten
sonra şunu yazdırır (buradaki cevap testlerde kullanılan sahte sunucudan
geldi):

```json
{
  "answer": "You need to give three months' written notice [1].",
  "answered": true,
  "citations": [1],
  "mode": "keyword",
  "model": "llama3.1:8b",
  "question": "How much notice do I need to give?",
  "reason": null,
  "sources": [
    {
      "cited": true,
      "heading": "3. Termination",
      "location": "p. 2",
      "n": 1,
      "path": "contracts/lease-agreement.pdf",
      "text": "Either party may terminate this agreement with three months written notice, ..."
    }
  ]
}
```

Belgelerde cevap yoksa `answer` `null`, `answered` `false` ve `reason`
`"not_in_documents"` olur; hiçbir pasaj eşleşmediyse `reason`
`"no_passages"` olur ve `sources` boştur.

`askdir status --json` şu anahtarları içerir: `root`, `index`,
`index_bytes`, `config`, `files`, `files_without_text`, `passages`,
`embeddings` (`model`, `api`, `url`, `embedded`, `missing` ya da `null`),
`chat` (`model`, `api`, `url` ya da `null`), `allow_remote`, `last_indexed`
(Unix zamanı) ve `stale` (`new`, `modified`, `deleted`).

## Dizin dosyası

`.askdir.db` sıradan bir SQLite 3 veritabanıdır (`PRAGMA user_version`'da
şema sürümü 1). `sqlite3` aracıyla açabilirsiniz:

| Tablo | İçerik |
|---|---|
| `files` | Göreli yol, biçim, boyut, değiştirilme zamanı (ns), içerik özeti (XXH3-64), pasaj sayısı, çıkarma hatası. |
| `passages` | Metin, başlık yolu, satır ya da paragraf aralığı, sayfa aralığı, dosya içindeki sıra. |
| `passages_fts` | Eşitlenmiş metin, başlık ve yol üzerinde FTS5 dizini (içeriksiz). |
| `embeddings` | Pasaj ve model başına bir vektör: little-endian `f32` değerler. |
| `meta` | Bölme ayarları, son çalıştırmanın zamanı ve dizin başka yerde duruyorsa klasör. |

Dosya SQLite'ın geri alma günlüğünü (rollback journal) kullanır; bu yüzden
`askdir index` yazarken yanında geçici bir `.askdir.db-journal` belirir ve
sonra kaybolur. `.askdir.db`'yi silmek her zaman güvenlidir; `askdir index`
yenisini oluşturur. Klasör bir depoysa `.askdir.db`'yi `.gitignore`'a
ekleyin.
