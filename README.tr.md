<p align="center">
  <img src="assets/banner.svg" alt="askdir: bir klasördeki belgelere soru sorun" width="820">
</p>

<p align="center">
  Bir klasörü gösterin ve içindeki belgelere soru sorun; her şey kendi bilgisayarınızda olur, cevaplar dayandığı dosyaları ve pasajları gösterir.
</p>

<p align="center">
  <a href="https://github.com/hytztrk-ux/askdir/actions/workflows/ci.yml"><img src="https://github.com/hytztrk-ux/askdir/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/lisans-MIT-blue.svg" alt="Lisans: MIT"></a>
  <img src="https://img.shields.io/badge/rust-1.88%2B-orange.svg" alt="Rust 1.88+">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey.svg" alt="Platformlar: Linux, macOS, Windows">
</p>

<p align="center">
  <a href="README.md">English</a> · <b>Türkçe</b> · <a href="README.zh-CN.md">简体中文</a>
</p>

---

askdir; sözleşme, not, kullanım kılavuzu ya da kod dolu bir klasörü okur,
metni pasajlara böler ve bunları verilerinizin yanında duran tek bir SQLite
dosyasında saklar. Bu dizinde hemen, hiçbir model olmadan arama
yapabilirsiniz. Bilgisayarınızda bir model çalıştırıyorsanız (Ollama,
llama.cpp, LM Studio ve benzerleri), `askdir ask` en uygun pasajları soruyla
birlikte modele verir ve cevabı, açıp kontrol edebileceğiniz numaralı
kaynaklarla yazdırır. Hiçbir şey yüklenmez: siz açıkça izin vermedikçe askdir
bilgisayarınızda olmayan bir model sunucusuyla konuşmayı reddeder. Kurulacak
bir çalışma ortamı olmayan tek bir programdır; elinde bir klasör belge ve
onlarla ilgili bir sorusu olan herkes için.

<p align="center">
  <img src="assets/search.svg" alt="askdir index ve askdir search: klasör dizinlenir, arama bir PDF kira sözleşmesinin 2. sayfasındaki fesih maddesini bulur ve eşleşen kelimeyi vurgular" width="820">
</p>

<p align="center"><sub>Release derlemesinin küçük bir örnek klasördeki gerçek çıktısı (iki PDF,
iki DOCX, Markdown, HTML, CSV ve metin dosyası; İngilizce ve Türkçe).</sub></p>

Türkçe arama da aynı şekilde çalışır: büyük/küçük harf ve aksanlar
eşitlenir, bu yüzden Türkçe harfler olmadan yazılan "kombi basinc dusuk",
"Su basıncı düşük" ifadesini bulur:

<p align="center">
  <img src="assets/search-tr.svg" alt="Türkçe çıktıyla askdir search ve askdir status; Türkçe harfsiz yazılan sorgu Türkçe harfli kelimelerle eşleşir" width="820">
</p>

## Hızlı başlangıç

Bugün kurmanın yolu kaynaktan derlemektir (Rust 1.88 veya üstü).
Linux, macOS ve Windows için hazır derlemeler [Releases sayfasında](https://github.com/hytztrk-ux/askdir/releases).

```sh
cargo install --git https://github.com/hytztrk-ux/askdir --locked

cd ~/Belgeler/sozlesmeler
askdir index                      # bu klasörde .askdir.db oluşturur
askdir search "ihbar süresi"      # sıralı pasajlar, model gerekmez
```

Soru sormak için bilgisayarınızda bir model çalıştırın ve askdir'e
tanıtın. [Ollama](https://ollama.com) ile:

```sh
ollama pull llama3.1:8b
askdir init                       # açıklamalı bir askdir.toml yazar
$EDITOR askdir.toml               # [chat] model = "llama3.1:8b"
askdir ask "Kira sözleşmesini feshetmek için ne kadar önceden bildirmeliyim?"
askdir chat                       # art arda sorular, devam sorularıyla
```

Bir cevap böyle görünür. Bu örnek, gerçek bir modelle değil, release
derlemesinin test takımındaki senaryolu sahte (mock) sunucuya karşı
çalıştırılmasıyla üretildi; yani cevabın metni hazırdır, düzen ise askdir'in
yazdırdığı düzendir:

```text
$ askdir ask "How much notice do I need to give to end the lease?"
Asking llama3.1:8b with 5 passage(s)...
You need to give three months' written notice, sent by registered letter or
e-mail [1]. During the first year you may only terminate for job relocation [1].

Sources
  [1] contracts/lease-agreement.pdf, p. 2, 3. Termination
```

Pasajlarda cevap yoksa modelden bunu söylemesi istenir; askdir da "Dizinlenen
belgelerde bu sorunun cevabı yok gibi görünüyor." yazar, modele verilen
pasajları listeler ve 1 koduyla çıkar.

## Neler yapar

- **Biçimler:** düz metin, Markdown, kaynak kod, HTML, PDF (metin katmanı),
  DOCX ve CSV/TSV. Her pasaj nereden geldiğini bilir: satırlar, sayfa,
  paragraf ya da satır numarası ve altında durduğu başlık.
- **Yapıya saygılı pasajlar:** her başlık yeni bir pasaj başlatır, paragraflar
  yaklaşık 1000 karaktere kadar bir araya getirilir, uzun paragraflar cümle
  sonlarından bölünür ve komşu pasajlar biraz örtüşür.
- **Artımlı:** `askdir index`, boyutu ve değiştirilme zamanı aynı kalan
  dosyaları atlar, yalnızca dokunulmuş dosyaları ayırt etmek için kalanların
  özetini (hash) hesaplar ve silinen dosyaları dizinden çıkarır. `askdir watch`
  bunu birkaç saniyede bir tekrarlar.
- **Yok sayma dosyalarınıza uyar:** `.gitignore`, `.ignore` ve
  `.askdirignore`; ayrıca yapılandırmadaki `exclude` desenleri ve boyut
  sınırı.
- **Modelsiz arama:** BM25 sıralamalı SQLite FTS5. Sorular anlamlı
  kelimelerine indirgenir (İngilizce ve Türkçe dolgu kelimeleri atılır),
  herhangi bir kelime eşleşebilir, uzun kelimeler ön ek olarak da eşleşir
  ("sözleşme", "sözleşmesi"ni bulur) ve eşleşmeler vurgulanır.
- **Türkçeye uygun eşitleme:** aramada `I`, `İ`, `ı` ve `i` aynı harf sayılır,
  aksanlar yok sayılır; böylece "ISTANBUL", "İstanbul" ve "istanbul"
  birbirini bulur. Eski Windows-1254 metin dosyaları doğru okunur.
- **İsteğe bağlı gömme vektörleri (embeddings):** askdir'i yerel bir gömme
  uç noktasına (Ollama ya da OpenAI uyumlu herhangi bir `/embeddings`)
  yönlendirirseniz vektörler aynı dosyada saklanır. Arama bu durumda BM25 ile
  kosinüs benzerliğini sıra birleştirmeyle (reciprocal rank fusion)
  harmanlar; böylece "kira sözleşmesini iptal etmek" diye sorduğunuzda
  "sözleşmenin feshi"ni de bulabilir. Gömme vektörleri olmadan da her şey
  çalışır.
- **Cevaplar yalnızca belgelerinizden:** `ask` ve `chat`, en uygun pasajları
  yerel sohbet modeline yalnızca onlardan cevap vermesi, pasaj numaralarını
  göstermesi ve cevap orada yoksa bunu söylemesi talimatıyla gönderir. Cevap
  yazıldıkça ekrana akar, gösterilen kaynaklar sonunda listelenir.
- **Bilgisayarınızda kalır:** `allow_remote = true` ayarlanmadıkça model uç
  noktaları `localhost`, `127.0.0.1` ya da `::1` olmalıdır. Telemetri yok,
  hesap yok.
- **Betiklere uygun:** `search`, `ask` ve `status` için `--json`, belgelenmiş
  çıkış kodları, İngilizce veya Türkçe çıktı.

## Nasıl çalışır

```mermaid
flowchart LR
    folder[Klasörünüz] --> walk[Tarama<br/>yok sayma dosyaları, boyut sınırı]
    walk --> extract[Metin çıkarma<br/>txt, md, kod, html, pdf, docx, csv]
    extract --> chunk[Pasajlar<br/>başlıklar, paragraflar, örtüşme]
    chunk --> db[(.askdir.db<br/>pasajlar, FTS5, vektörler)]
    chunk -. isteğe bağlı .-> emb[Yerel gömme sunucusu]
    emb -.-> db
    q[Soru] --> search[BM25 + kosinüs<br/>sıra birleştirme]
    db --> search
    search --> results[askdir search<br/>sıralı pasajlar]
    search --> chat[Yerel sohbet modeli<br/>yalnızca pasajlardan cevap]
    chat --> answer[askdir ask<br/>cevap + numaralı kaynaklar]
```

Dizin tek bir SQLite dosyasıdır: klasörün kökündeki `.askdir.db`. İçindeki
dosya yolları görelidir; klasörü dizinle birlikte taşıyabilir ya da
kopyalayabilirsiniz. Arama terimleri ve dizinlenen metin, SQLite'ın
ayrıştırıcısına ulaşmadan önce aynı eşitleme adımından geçer; böylece
büyük/küçük harf, aksanlar ve Türkçedeki noktalı ve noktasız I iki tarafta da
aynı davranır. Karma arama her sıralamadan ilk 50 pasajı alır ve bunları sıra
birleştirmeyle (k = 60) harmanlar; böylece iki ölçeğin birbirine göre
ayarlanması gerekmez.

## Diğer seçeneklerle karşılaştırma

| | askdir | Masaüstü arama (Spotlight, Windows Search, recoll) | Belge yüklemeli sohbet uygulaması | Kendi sunucunuzda RAG web uygulaması |
|---|---|---|---|---|
| Soruları cevaplar | Evet, yerel modelinizle, kaynak pasajlarla | Hayır, dosya bulur | Evet | Evet |
| Modelsiz arama | Evet, pasaj düzeyinde, vurgulu | Evet, çoğunlukla dosya düzeyinde | Hayır | Bazen |
| Belgeleriniz nereye gider | Hiçbir yere; siz aksini söylemedikçe model bu makinede çalışmalıdır | Yerelde kalır | Genellikle sağlayıcıya | Sizin sunucunuza |
| Ne kurarsınız | Tek program; dizin verinin yanında tek bir dosya | İşletim sisteminde hazır ya da bir paket | Bir uygulama ya da tarayıcı | Genellikle konteynerler, bir vektör veritabanı ve bir web yığını |
| Taranmış PDF'ler (OCR) | Hayır | Bazıları | Genellikle evet | Çoğu zaman |

OCR'a, ekipçe paylaşılan bir dizine ya da web arayüzüne ihtiyacınız varsa
kendi sunucunuzda çalışan bir RAG uygulaması daha uygundur. askdir, tek kişi
ve tek klasör için, terminalden kullanılmak üzere yazıldı.

## Ölçülen değerler

Derlendiği makinede (Linux x86_64, glibc, aynı anda çalışan başka
derlemelerle paylaşılan 2 çekirdek), release derlemesiyle ölçüldü. Geçen süre
ve en yüksek bellek kullanımı her komutun etrafında Python'un
`subprocess`/`resource` modülleriyle alındı. Bunlar ölçümdür, garanti
değildir.

| | |
|---|---|
| Release derlemesi (`target/release/askdir`, sembolleri ayıklanmış) | 5,8 MiB (6 086 520 bayt) |
| 10 109 dosyanın ilk dizinlenmesi (projenin bağımlılık kaynaklarındaki tüm `.rs` ve `.md` dosyaları, 156 MiB) | 21-25 sn (iki çalıştırma), 198 320 pasaj, en yüksek bellek 21,2-21,8 MiB |
| Bu dizinin boyutu (`.askdir.db`) | 242,4 MiB |
| Hiçbir şey değişmemişken yeniden dizinleme | 0,06-0,20 sn |
| Bu 198 320 pasajda anahtar kelime araması | Sorgu başına 10-50 ms, en yüksek bellek 14 MiB'ın altında |
| 384 boyutlu vektörleri olan 22 349 pasajda karma arama | Sorgu başına 30-50 ms, sorguyu gömen istek dahil |
| Bu 22 349 pasajın dizini, vektörsüz / vektörlü | 22,4 MiB / 66,0 MiB |

Karma arama ölçümünde gerçek bir gömme modeli değil, sözde rastgele 384
boyutlu vektörler döndüren yerel bir Python sahte sunucusu kullanıldı; yani
bu değerler herhangi bir modelin hızını değil, askdir'in kendi maliyetini
(her vektörü okuyup karşılaştırmayı) gösterir. Gerçek bir modelle,
`askdir index` sırasında her pasajın gömülmesi donanımınızın o model için
gerektirdiği kadar sürer; sorgunun gömülmesi her aramaya bir model çağrısı
ekler. Vektörler tam taramayla karşılaştırılır; on binlerce pasaj için
sorun değildir, ötesinde orantılı olarak yavaşlar.

## Belgeler

Tam başvuru belgesi [docs/reference.tr.md](docs/reference.tr.md) dosyasında:
her komut ve seçenek, çıkış kodları, tüm yapılandırma anahtarları, eşitleme
ve sıralamanın nasıl çalıştığı, modele gönderilen istem (prompt), Ollama,
llama.cpp ve LM Studio kurulumu, JSON çıktısı ve dizin dosyasının yapısı.
Açıklamalı örnek yapılandırma [`askdir.example.toml`](askdir.example.toml)
dosyasında; `askdir init` aynı dosyayı yazar.

## Sınırlamalar

askdir 0.1'in yapmadığı ya da sınırlı yaptığı şeyler:

- **OCR yok.** Taranmış PDF'lerin ve metin fotoğraflarının metin katmanı
  yoktur, dolayısıyla dizinlenecek bir şey de yoktur. `askdir index` bu
  dosyaları "çıkarılabilir metin yok" diye listeler.
- **PDF metni, metin katmanında yazıldığı haliyle alınır.** Çok sütunlu
  düzenler, tablolar ve dipnotlar karışık sırayla çıkabilir; başlıklar yazı
  boyutundan tahmin edilir. Şifreli PDF'ler atlanır. Eski `.doc`, `.odt`,
  `.rtf`, `.xlsx`, `.pptx` ve e-kitaplar okunmaz.
- **Cevap kalitesi modelinize bağlıdır.** askdir pasajları seçer, modele
  yalnızca onlardan cevap vermesini ve onları göstermesini söyler; ama küçük
  bir yerel model yine de bir pasajı yanlış okuyabilir, yanlış numara
  verebilir ya da talimatı yok sayabilir. Listelenen kaynakları kontrol edin.
- **Anahtar kelime araması eş anlamlıları kaçırır.** Gömme vektörleri
  olmadan "iptal", "fesih"i bulmaz. Kökü yazdığınızda ön ek eşleşmesi Türkçe
  eklerde işe yarar ("sözleşme", "sözleşmesi"ni bulur), ama tersi olmaz; kök
  değiştiğinde de olmaz ("fesih", "feshedebilir"i bulmaz). Kök bulma
  (stemming) ya da eş anlamlı listesi yoktur.
- **Gerçek model sunucuları yalnızca taklit edildi.** Ollama ve OpenAI uyumlu
  API'ler (akan sohbet cevabı, gömme vektörleri, hata cevapları), yayımlanmış
  API biçimlerine göre yazılmış yerel sahte sunuculara karşı test edildi;
  çalışan bir Ollama, llama.cpp ya da LM Studio'ya karşı değil. Yukarıdaki
  örnek cevap da böyle bir sahte sunucudan geliyor.
- **Kısa sohbet hafızası.** `askdir chat`, küçük bağlam pencerelerine sığmak
  için son altı soru ve cevabı (pasajları olmadan) tutar; uzun soru zincirleri
  konuşmanın başını kaybeder.
- **Vektör araması tam taramadır.** On binlerce pasaja kadar rahattır;
  yaklaşık en yakın komşu dizini yoktur.
- **`askdir watch` yoklama yapar** (varsayılan olarak 10 saniyede bir);
  dosya sistemi bildirimlerini kullanmaz ve her seferinde tüm klasörü tarar.
- **Dizin metinden büyüktür.** Yukarıdaki ölçümde kaynak metnin yaklaşık 1,5
  katı; gömme vektörleriyle daha fazla.
- İşletim sisteminden, SQLite'tan ya da bir model sunucusundan gelen hata
  ayrıntıları `--lang tr` ile de İngilizcedir.

## Yol haritası

Fikirler, söz değil:

- `askdir watch` için dosya sistemi bildirimleri.
- Daha fazla biçim: ODT, XLSX, PPTX, EPUB, e-posta (`.eml`, mbox).
- Anahtar kelime araması için isteğe bağlı hafif bir Türkçe ve İngilizce kök
  bulucu.
- Bulunan pasajların yerel bir cross-encoder ile yeniden sıralanması.
- Bir soruyu bazı dosya ya da klasörlerle sınırlamak için `askdir ask --files`.
- Çok büyük klasörler için yaklaşık bir vektör dizini.
- Kuruluysa harici bir araçla OCR.

## Katkıda bulunma

Hata bildirimleri ve pull request'ler İngilizce ya da Türkçe olarak
memnuniyetle karşılanır. Bkz. [CONTRIBUTING.md](CONTRIBUTING.md).

## Lisans

[MIT](LICENSE) © The askdir contributors

---

<p align="center"><sub><a href="https://nexnexus.com">NEXNEXUS</a> bünyesinde geliştirilip sürdürülüyor.</sub></p>
