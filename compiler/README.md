# Cantle derleyicisi — 0.1 "Kıvılcım" iskeleti

Bu klasör Cantle dilinin derleyicisidir. 0.1 sürümü bir **iskelettir**: kaynağı belirteçlere
ayıran sözlük çözümleyici, hata kurtarmalı özyinelemeli ayrıştırıcı, Türkçe tanılar ve bunları
kullanan `cantle` komut satırı aracı burada. Anlam çözümleme (ad çözümleme, tür denetimi,
ödünç/ömür denetimi, efekt denetimi), ara düzey IR ve kod üretimi henüz yoktur; `cantle check`
yalnızca sözlük ve sözdizimi denetler.

Rust ile yazılmıştır (çalışma alanı sürümü 0.1.0, edition 2021, en düşük Rust 1.75). Dış
bağımlılık yalnızca `unicode-ident`'tir (Unicode tanımlayıcı kuralları); başka crate yoktur.

## Tek bakışta

| Bileşen | Durum |
|---|---|
| Sözlük çözümleme (`cantle-lexer`) | Var — dil referansı §2'nin tamamı: yorumlar, dizgiler, ham dizgiler, enterpolasyon, sayılar, etiketler, satır sonu kuralları |
| Ayrıştırma (`cantle-parser`) | Var — öğe/deyim/ifade/desen/tür gramerinin tamamı, hata kurtarma, derinlik ve tanı sınırı |
| Tanılar (`cantle-diag`) | Var — Türkçe, insan okunur ve JSON biçimi, `E00xx` kodları |
| Komut satırı (`cantle-cli`) | Var — `lex`, `parse [--json]`, `check [--json]`, `--version`, `--help` |
| Uyum testi | 106/106 referans bloğu tanısız (bkz. [CONFORMANCE.md](CONFORMANCE.md)) |
| Ad çözümleme, tür denetimi, ödünç denetimi, efekt denetimi | **Yok** (0.2+) |
| HIR / MIR / optimizasyon / LLVM kod üretimi / çalışma zamanı | **Yok** (0.2+) |
| LSP, biçimlendirici, REPL, paket yöneticisi | **Yok** (0.2–0.3) |

## Hızlı başlangıç

```sh
cd compiler
cargo build --release
./target/release/cantle check ../examples/merhaba.cnt
# examples/merhaba.cnt: hata yok
./target/release/cantle check ../examples/tur.cnt
# examples/tur.cnt: hata yok
cargo test
```

`examples/merhaba.cnt` ve `examples/tur.cnt`, depo kökündeki `README.md`'nin "Cantle 60
saniyede" bölümündeki iki örneğin birebir kopyasıdır (bkz. [`../examples/`](../examples/)).

## Depo düzeni

```
compiler/
├─ Cargo.toml                 # çalışma alanı (workspace) bildirimi
├─ README.md                  # bu dosya
├─ CONFORMANCE.md             # uyum raporu ve bilinçli sapmalar
└─ crates/
   ├─ cantle-diag/            # konum (span), satır dizini, tanı, biçimlendirme
   │  └─ src/lib.rs
   ├─ cantle-lexer/           # belirteçleştirme
   │  └─ src/lib.rs
   ├─ cantle-parser/          # ayrıştırıcı + ağaç
   │  ├─ src/lib.rs           # parse(), parse_fragment()
   │  ├─ src/ast.rs           # NodeKind, Node, Element, Tree, döküm (metin + JSON)
   │  ├─ src/parser.rs        # özyinelemeli inişli ayrıştırıcı
   │  └─ tests/
   │     ├─ conformance.rs    # referans belgedeki 106 blok
   │     └─ fuzz.rs           # bozulmuş kaynaklarla çökme testi
   └─ cantle-cli/             # `cantle` ikilisi
      ├─ src/main.rs
      └─ tests/cli.rs         # uçtan uca komut satırı testleri
```

## Mimari

```
kaynak (.cnt)
   │
   ▼
cantle-lexer ──► belirteçler (NL belirteçleri dahil) + sözlük tanıları + yorumlar
   │
   ▼
cantle-parser ──► ağaç (düğümler + belirteç yaprakları, her biri konumlu) + sözdizimi tanıları
   │
   ▼
cantle-diag ────► insan okunur ya da JSON tanı çıktısı
   │
   ▼
cantle-cli ─────► lex / parse / check
```

### Crate haritası

| Crate | Sorumluluk | Bağımlılık | Test |
|---|---|---|---:|
| `cantle-diag` | `Span`, `LineIndex` (LF/CRLF/CR, 1 tabanlı satır/sütun), `Severity` (`hata`/`uyarı`/`lint`), `Diagnostic` (kod, konum, ileti, etiket, yardım, notlar), `Renderer` (insan + JSON), `json_string`, `sort_diagnostics` | yok | 7 birim |
| `cantle-lexer` | `lex(src)` / `lex_at(src, taban)`: `TokenKind` (94 tür), `Token`, dizgi enterpolasyonu (`StringPart::Text` / `Interp` + isteğe bağlı `FormatSpec`), yorumlar (`//`, `///`, `//!`, iç içe `/* */`), satır sonu kuralları | `cantle-diag`, `unicode-ident` | 27 birim |
| `cantle-parser` | `parse(src, dosya)` ve `parse_fragment(src, dosya)`; `ast.rs` içinde `NodeKind` (114 düğüm türü), `Node`, `Element`, `Tree`; `Parser` (özyinelemeli iniş + ikili işleçlerde öncelik tırmanması, hata kurtarma, `MAX_DEPTH = 128`, `MAX_DIAGNOSTICS = 64`) | `cantle-diag`, `cantle-lexer` | 23 birim + 3 uyum + 5 fuzz |
| `cantle-cli` | `cantle` ikilisi: komut satırı ayrıştırma, dosya/stdin okuma, çıktı biçimleri, çıkış kodları | üçü de | 21 uçtan uca |

Toplam: **86 test** (`cargo test`).

### Akış

1. `cantle-lexer::lex` kaynağı UTF-8 olarak tarar; BOM'u atlar; belirteçleri, yorumları ve
   sözlük tanılarını döndürür. Belirteç konumları bayt cinsindendir (kaynağın tamamına göre
   mutlak); `cantle-diag::LineIndex` bunları satır/sütuna çevirir.
2. `cantle-parser::parse` aynı kaynağı yeniden sözlükler (ayrı bir sözlük çağrısı gerekmez),
   belirteçlerden ağacı kurar ve sözlük + sözdizimi tanılarını birleştirip belirlenimli
   sıraya (konum, sonra kod) koyar. `parse_fragment` aynı işi bir **deyim bloğu** köküyle
   yapar (dosyanın gövdesi gibi).
3. `cantle-cli` sonucu insan okunur ya da `--json` biçiminde yazar; hata tanısı varsa çıkış
   kodu 1'dir.

## Komut satırı aracı `cantle`

```
KULLANIM
    cantle <komut> [--json] <dosya>

KOMUTLAR
    lex <dosya>      Kaynağı belirteçlere ayırır ve belirteçleri listeler
    parse <dosya>    Kaynağı ayrıştırır ve sözdizimi ağacını döker
    check <dosya>    Sözlüksel ve sözdizimsel tanıları raporlar
    help             Yardımı yazdırır
    version          Sürümü yazdırır

SEÇENEKLER
    --json           Çıktıyı tek bir JSON belgesi olarak stdout'a yazar
    -h, --help       Yardımı yazdırır
    -V, --version    Sürümü yazdırır
```

- Dosya olarak `-` verilirse kaynak standart girdiden okunur (raporda `<stdin>` görünür).
- `help`/`yardım`, `version`/`sürüm` Türkçe takma adları da çalışır.
- Komutlar tek seferde tek dosya alır.

### Çıkış kodları

| Kod | Anlamı |
|---:|---|
| 0 | Başarılı; hata tanısı yok |
| 1 | Kaynakta en az bir hata tanısı var |
| 2 | Kullanım hatası (bilinmeyen komut/seçenek, eksik/fazla argüman) ya da dosya okunamadı |

İnsan okunur kipte **sonuç** (belirteç listesi, ağaç dökümü, `... : hata yok` satırı)
stdout'a, **tanılar** stderr'e gider. `--json` kipinde tek bir JSON belgesi stdout'a yazılır;
tanılar da o belgenin içindedir.

### Örnekler

```console
$ cantle --version
cantle 0.1.0 — Cantle derleyici iskeleti (sözlük + ayrıştırma; anlam çözümlemesi henüz yok)

$ cantle check examples/merhaba.cnt
examples/merhaba.cnt: hata yok

$ cantle check examples/merhaba.cnt --json
{"dosya":"examples/merhaba.cnt","tanılar":[],"hata":0,"uyarı":0}

$ cantle lex examples/merhaba.cnt | head -4
   2:1   use          use
   2:5   ident        std
   2:8   .            .
   2:9   ident        io

$ cantle parse examples/merhaba.cnt | head -6
(program
  (use_item use:"use"
    (use_path ident:"std" .:"." ident:"io" .:"." ident:"print"))
  (fn_item fn:"fn" ident:"main"
    (params (:"(" ):")")
    (block {:"{"
```

Hatalı bir dosyada:

```console
$ printf 'fn main() {\n    let a = 1;\n    let b = 2 let c = 3\n    if a < b < c {\n        print("x")\n}\n' > /tmp/bozuk.cnt
$ cantle check /tmp/bozuk.cnt
hata[E0012]: `;` Cantle'da deyim ayırıcı değildir; deyimleri satır sonuyla ayırın
  --> /tmp/bozuk.cnt:2:14
   |
 2 |     let a = 1;
   |              ^ bu noktalı virgülü kaldırın
   |
hata[E0030]: aynı satırda birden çok deyim yazılamaz; her deyimi yeni satıra alın
  --> /tmp/bozuk.cnt:3:15
   |
 3 |     let b = 2 let c = 3
   |               ^^^
   |
hata[E0027]: karşılaştırma işleçleri zincirlenemez
  --> /tmp/bozuk.cnt:4:14
   |
 4 |     if a < b < c {
   |              ^ ikinci karşılaştırma burada
   |
yardım: `a < b < c` yerine `a < b && b < c` yazın
hata[E0021]: `}` bekleniyordu; blok kapanmamış
  --> /tmp/bozuk.cnt:7:1
   |
 7 | 
   | ^
   |
/tmp/bozuk.cnt: 4 hata
$ echo $?
1
```

### JSON biçimleri

| Komut | Belge |
|---|---|
| `lex --json` | `{"dosya": "...", "belirteçler": [{"tur", "metin", "baş", "son", "satır", "sütun"}], "tanılar": [...]}` |
| `parse --json` | `{"dosya": "...", "ağaç": {"tur": "program", "baş", "son", "çocuklar": [...]}, "tanılar": [...]}` |
| `check --json` | `{"dosya": "...", "tanılar": [...], "hata": N, "uyarı": M}` |

Ağaçtaki her düğüm `{"tur": "<düğüm türü>", "baş": <bayt>, "son": <bayt>, "çocuklar": [...]}`,
her belirteç yaprağı `{"tur": "belirteç", "değer": "<kaynak metni>", "baş": <bayt>, "son": <bayt>}`
biçimindedir. Tanı nesnesi:

```json
{"kod":"E0012","önem":"hata","mesaj":"...","dosya":"...","satır":2,"sütun":14,"yardım":null,"notlar":[]}
```

`önem` değerleri `hata`, `uyarı`, `lint`'tir; 0.1'de yalnız `hata` üretilir. `yardım` ve
`notlar` boşsa `null` / `[]` olur. Konumlar (`baş`, `son`) 0 tabanlı bayt ofsetidir; `satır`
ve `sütun` 1 tabanlıdır ve sütun karakter (Unicode skaler) sayısıdır.

## Tanı kodları

Kod şeması dil referansı §17'deki aileye uyar: `E00xx` = sözlük ve ayrıştırma. 0.1 yalnız
`E00xx` ailesini kullanır; `E01xx` (sürüm/öznitelik/ABI), `E02xx` (tür), `E03xx` (ödünç),
`E04xx` (desen/tahsis), `E05xx` (tensor biçimi), `E09xx` (arayüz) sonraki sürümlerindir.

### Sözlük tanıları (`cantle-lexer`)

| Kod | Anlamı |
|---|---|
| `E0001` | Tanınmayan karakter |
| `E0002` | Geçersiz boşluk karakteri (boşluk ve sekme dışında, ör. U+00A0) |
| `E0003` | Dizgi değişmezi kapanmadı |
| `E0004` | Kaçış dizisi eksik (`\` sonrası karakter yok) |
| `E0005` | Karakter değişmezi kapanmadı (`'a'`) |
| `E0006` | Blok yorumu kapanmadı (`/* ... */`) |
| `E0007` | Geçersiz ondalık sayı soneki (geçerli: `f32`, `f64`) |
| `E0008` | Ham dizgi biçimi hatalı (`r"..."` ya da `r###"..."###`) |
| `E0009` | Tanımlayıcı 255 skalerdan uzun |
| `E0010` | Kaynakta NUL (U+0000) |
| `E0011` | Dizgi enterpolasyonunda tek `}` (`}}` yazılmalı) |

### Sözdizimi tanıları (`cantle-parser`)

| Kod | Anlamı |
|---|---|
| `E0012` | `;` deyim/öğe ayırıcı değil (satır sonu kullanın) |
| `E0020` | Beklenmeyen belirteç (ör. eşleşmeyen `}`) |
| `E0021` | Belirli bir belirteç bekleniyordu (`)`, `,`, `{`, `}`, ad, ...) |
| `E0022` | İfade bekleniyordu |
| `E0023` | Desen bekleniyordu |
| `E0024` | Tür bekleniyordu |
| `E0025` | Öğe bekleniyordu (üst düzeyde deyim yazılmış olabilir) |
| `E0026` | Deyim bekleniyordu |
| `E0027` | Karşılaştırma işleçleri zincirlenemez (`a < b < c`) |
| `E0028` | İç içe geçme çok derin (özyineleme sınırı) ya da çok fazla hata; ayrıştırma durduruldu |
| `E0030` | Aynı satırda birden çok deyim/öğe |

Her tanıda kod, konum, Türkçe ileti ve çoğunlukla bir etiket ya da `yardım:` satırı bulunur.
`E0028` iki durumda çıkar: iç içe geçme 128 seviyeyi aşarsa (yığın taşmasına karşı) ve tanı
sayısı 64'ü aşarsa (tek bir "çok fazla hata" tanısı eklenir, ayrıştırma durur).

## Sözlük kuralları (özet)

- **Kodlama:** UTF-8; baştaki BOM atlanır.
- **Tanımlayıcılar:** Unicode `XID_Start` / `XID_Continue` (+ `_`), en fazla 255 skaler. Türkçe
  harfler (`ğ`, `ş`, `ü`, `ç`, `ö`, `ı`, `İ`) geçerlidir.
- **Yorumlar:** `//` satır sonuna kadar, `///` doküman yorumu, `//!` modül dokümanı, `/* ... */`
  blok yorumu (iç içe geçebilir). Yorumlar belirteç akışına girmez; `lex` sonucunda ayrı
  `comments` listesinde döner.
- **Sayılar:** ondalık, `0x` onaltılık, `0o` sekizlik, `0b` ikilik; `_` ayırıcı; ondalık
  kesirli (`3.14`, `1e-3`) ve `f32`/`f64` sonekleri. `3.9.to_int()` gibi bir metot çağrısı
  ondalık sayı olarak okunur (en uzun eşleşme).
- **Dizgiler:** `"..."` kaçış dizileri ve `{ifade}` enterpolasyonu; `{{` / `}}` gerçek süslü
  parantez; enterpolasyon içinde isteğe bağlı biçim belirteci (`{x:.2}`). Ham dizgiler
  `r"..."` ve `r###"..."###` (0–255 `#`, enterpolasyon yok).
- **Karakterler ve etiketler:** `'a'`, `'\n'`; `'dis:` döngü etiketi.
- **Satır sonları:** `NL` belirteci deyimleri ayırır. Şu durumlarda bastırılır: `(...)` ve
  `[...]` içinde (ama o aralıkta bir `{ ... }` bloğu varsa blok içinde bastırılmaz); süreklilik
  belirteçlerinden sonra (`+ - * / % == != < <= > >= && || & | ^ << >> , : -> => = += ... . :: ( [ @ in if match let var return with else ..< ..= .. |`); `.` veya `else`
  belirtecinden önce; `{` sonrası ve `}` öncesi. Ardışık satır sonları tek `NL`'dir.
- **İki bilinçli istisna:** `?` ve `use mod.*` içindeki `*` satırı sürdürmez (referansın kendi
  örnekleri böyle gerektirir). Ayrıntı ve gerekçe: [CONFORMANCE.md](CONFORMANCE.md).

## Ayrıştırıcı

- **Yöntem:** özyinelemeli iniş; ikili işleçler öncelik tırmanmasıyla tek bir işlevde
  çözülür. Öncelik (gevşekten sıkıya): `||` → `&&` → karşılaştırmalar (zincirlenemez) → `|` →
  `^` → `&` → `<< >>` → `+ -` → `* / %`; en dışta aralıklar (`..<`, `..=`), en içte tekli
  işleçler (`! - + ~ * & await`) ve son ek işlemleri (`.alan`, `.0`, `::<T>`, `::ad`, `(...)`,
  `[...]`, `?`, sonda kapanış bloğu).
- **Ağaç:** `cantle_parser::ast` içindeki `Tree`/`Node`/`Element`. Her düğümün bir `NodeKind`'ı
  ve bir `Span`'ı vardır; yapraklar kaynak belirteçleridir (`Element::Token`). Ağaç **kayıpsız
  değildir**: yorumlar ve satır sonları ağaçta yer almaz (yorumlar `lex` sonucunda kalır).
- **Döküm:** `Tree::dump(src)` s-expressions biçiminde okunaklı metin, `Tree::dump_json(src)`
  JSON üretir. `cantle parse` bunları yazdırır.
- **Hata kurtarma:** beklenmeyen belirteçte ayrıştırıcı satır sonuna, virgüle ya da kapanış
  ayracına kadar atlar, `error` düğümü bırakır ve devam eder. Eşleşmeyen `}` üst düzeyde
  `E0020` verir; eksik kapanış `E0021` verir. Panik yoktur, `todo!()`/`unimplemented!()` yoktur.
- **Sınırlar:** iç içe geçme 128 seviyede (`E0028`), tanı sayısı 64'te (son bir `E0028` ile)
  durur; böylece bozuk girdi yığını taşırmaz.
- **İleriye dönük sözdizimi:** `actor`, `async`/`await`, `par for ... reduce`, `region`,
  `any`, `impl` kısıtları, `with` efekt yan tümceleri, `@gpu`, `@noalloc`, `grad`, `extern "c"`
  blokları gibi 0.2+ özellikler **tanı üretmeden** ayrıştırılır; anlamları denetlenmez.
- **Bağlamsal anahtar sözcükler:** `mut`, `null`, `borrow`, `inout`, `sink`, `as`, `test`,
  `bench`, `expect` sözlükte tanımlayıcıdır; ayrıştırıcı bunları yalnız beklediği yerde özel
  olarak yorumlar.

## Testler

```sh
cargo test                 # 86 test
cargo test -p cantle-parser --test conformance -- --nocapture   # uyum: 106/106
cargo test -p cantle-parser --test fuzz -- --nocapture          # fuzz: N bozulmuş kaynak
```

| Test kümesi | Ne dener | Sayı |
|---|---|---:|
| `cantle-diag` birim | Konum/satır/sütun hesabı (LF, CRLF, CR, Unicode), tanı sıralama, insan ve JSON biçimi, kaçışlar | 7 |
| `cantle-lexer` birim | Her belirteç türü, sayılar, dizgiler, enterpolasyon, ham dizgiler, yorumlar, satır sonu bastırma kuralları, sözlük tanıları, mutlak konumlar | 27 |
| `cantle-parser` birim | Öncelik, `>>` bölme, yapı değişmezi/koşul ayrımı, `if let`, sonda kapanış, `?`, enterpolasyon konumları, hata kurtarma, derinlik sınırı, ileriye dönük sözdizimi, döküm/JSON | 23 |
| `cantle-parser` uyum | Referans belgedeki 106 ```` ```cnt ```` bloğu (86 tam program + 20 gövde parçası), `examples/*.cnt` | 3 |
| `cantle-parser` fuzz | Tohumlu üreteçle bozulmuş 3120 kaynak (13 tohum × 240) + 400 belirteç çorbası + 200 ayraç seli + 8×3 aşırı derin yapı: panik yok, konumlar sınır içinde, tanı sayısı sınırlı | 5 |
| `cantle-cli` uçtan uca | Sürüm/yardım, çıkış kodları, `lex`/`parse`/`check` insan ve JSON çıktısı, stdin, hata tanıları, geçersiz JSON üretmemek | 21 |

Fuzz testi deterministiktir (tohumlu LCG); her çalıştırmada aynı girdileri üretir ve ayrı
bir crate gerektirmez (`cargo fuzz` ağırlığına gerek yoktur).

## Bilinen sınırlar

- **Yalnız sözdizimi:** `cantle check` sözlük + ayrıştırma yapar. Ad çözümleme, tür denetimi,
  ödünç/ömür denetimi, efekt denetimi, `@noalloc` doğrulaması, `@must_use` denetimi, tanımlı
  olmayan ad, yinelenen tanım, erişilebilirlik (`pub`) gibi denetimler yoktur.
- **Uyarı ve lint yok:** 0.1 hiç `uyarı` ya da `lint` tanısı üretmez; `W0xxx` ve `L0xxx`
  aileleri boştur.
- **Sürüm/öznitelik denetimi yok:** ileriye dönük anahtar sözcükler ve bilinmeyen öznitelikler
  `E01xx` ile reddedilmez; sessizce kabul edilir.
- **Tek dosya:** `use` yolları çözülmez, `mod` gövdeleri ayrı dosyadan okunmaz; modül grafiği,
  paket yöneticisi ve `cantle.toml` yoktur.
- **Ağaç kayıpsız değil:** yorumlar ve satır sonları ağaçta yoktur; biçimlendirici (fmt) bu
  ağaçtan yeniden üretim yapamaz, kayıpsız CST (rowan tarzı) sonraki işlerdendir.
- **Biçimlendirme araçları yok:** `fmt`, `lint`, `lsp`, `dbg`, `repl`, `test` koşucusu, `doc`,
  `--explain` ve renkli çıktı yoktur (renk, terminal algılama ve `--no-color` 0.2'de).
- **Tanı kodları taslak:** §17'ye göre kodlar 0.1 yayınında sabitlenir; bu iskelette
  `E0001`–`E0012`, `E0020`–`E0028`, `E0030` kullanılır.
- **Kapsam dışı bırakılan dil özellikleri:** makro, derleme zamanı `const fn`, `grad(grad(f))`,
  çoklu geri dönüş, VBİ yok; bunlar zaten dil tasarımında 0.2+ fazındadır.
- **Platform:** yalnız Linux/macOS/Windows masaüstünde CLI olarak denenmiştir; wasm hedefi yok.

## Yol haritası

Plan §13.2 (ardışık düzen) ve §20 (depo yapısı) sırasıyla sonraki crate'ler. Bu iskelette
kurulan `cantle-diag` (planda `cantle-diagnostics`), `cantle-lexer`, `cantle-parser` ve
`cantle-cli` o listenin ilk halkalarıdır.

| Sıra | Crate | Sorumluluk | Sürüm |
|---:|---|---|---|
| 1 | `cantle-syntax` | Tipli AST, kayıpsız CST (rowan tarzı), ağaç sorguları | 0.1–0.2 |
| 2 | `cantle-hir` | Ad çözümleme, modül/paket grafiği, desugaring, tanım haritası (def map) | 0.2 |
| 3 | `cantle-types` | Çift yönlü yerel çıkarım, generikler, arayüzler, coherence, const generics | 0.2 |
| 4 | `cantle-borrow` | Ödünç/ömür çıkarımı ve denetimi, bölge (region) denetimi, `@noalloc` analizi | 0.2 |
| 5 | `cantle-effects` | Efekt çıkarımı ve denetimi (`async`, `grad`, `io`, `with`) | 0.2–0.3 |
| 6 | `cantle-mir` | SSA tabanlı orta düzey IR, drop elaboration, monomorfizasyon | 0.2 |
| 7 | `cantle-opt` | MIR optimizasyonları, sınır denetimi eleme, kaçış analizi | 0.2 |
| 8 | `cantle-const-eval` | `const fn`, dizi/tensör boyutları, derleme zamanı değerlendirme | 0.2 |
| 9 | `cantle-codegen-llvm` | LLVM IR üretimi, debug bilgisi (DWARF/PDB), LTO, PGO | 0.1–0.2 |
| 10 | `cantle-codegen-cranelift` | Hızlı debug derlemesi, REPL/JIT | 0.2–0.3 |
| 11 | `cantle-codegen-gpu` | SPIR-V (0.4), CUDA/HIP (0.5) | 0.4+ |
| 12 | `cantle-interp` | Yorumlayıcı (REPL, `const fn` için) | 0.2–0.3 |
| 13 | `cantle-db` | Sorgu tabanlı artımlı derleme (salsa), `parse(file)`, `type_of(fn)`, `mir_of(fn)` | 0.2 |
| 14 | `cantle-lsp` | Dil sunucusu: tanılama, tamamlama, tanıma gitme, biçimlendirme | 0.2–0.3 |
| 15 | `cantle-fmt` / `cantle-lint` | Biçimlendirici (`cantle fmt`), lint (`cantle lint`) | 0.2 |
| 16 | `cantle-doc` / `cantle-test` / `cantle-bench` | `///` doküman üretimi, `test`/`bench` koşucusu | 0.2–0.3 |
| 17 | `cantle-bindgen` / `cantle-abi` | C/C++/Rust/Python/JS köprüleri, C ABI, `@repr(c)`, sembol görünürlüğü | 0.2–0.4 |

Bu iskeletin hemen ardından yapılacak işler, sırasıyla:

1. `cantle-syntax`: tipli AST ve kayıpsız CST; ağaç düğümlerini `cantle-ast` gibi tek bir
   katmanda toplamak.
2. `E01xx` ailesi: ileriye dönük anahtar sözcükler için "bu sürümde desteklenmiyor"
   tanıları, bilinmeyen öznitelik denetimi, `extern "..."` ABI adı denetimi.
3. `cantle-hir`: ad çözümleme ve modül grafiği (ilk gerçek anlam denetimi).
4. Tanı altyapısı: golden (tanı) testleri, `--explain`, renkli çıktı, `--no-color`.
5. Fuzz hedefleri (`cargo fuzz`) ve sürekli tümleştirme; 24 saatlik fuzz koşusu hedefi
   (plan §19.1 çıkış kriteri).
6. `cantle-fmt` ve `cantle-lsp` iskeletleri; biçimlendiricinin ilk sürümü kayıpsız CST'ye
   dayanır.

## Belgeler

- Dil referansı: [`../docs/reference/Cantle-Dil-Referansi.md`](../docs/reference/Cantle-Dil-Referansi.md)
- Dilbilgisi (EBNF): [`../docs/reference/grammar.ebnf`](../docs/reference/grammar.ebnf)
- Proje planı: [`../docs/plan/Cantle-Proje-Plani.md`](../docs/plan/Cantle-Proje-Plani.md)
- Uyum raporu ve sapmalar: [CONFORMANCE.md](CONFORMANCE.md)
- Açık sorular ve kararlar: [`../docs/reference/Acik-Sorular-Kararlari.md`](../docs/reference/Acik-Sorular-Kararlari.md)

## Katkı

Kod Türkçe yorumlanmıştır ve tanı metinleri Türkçedir; yeni bir tanı eklerken kodu §17
ailesine uydurun, `yardım:` satırını yazın ve `CONFORMANCE.md` ile bu README'deki tabloyu
güncelleyin. Ayrıştırıcıda yeni bir sözdizimi eklerken önce
`docs/reference/grammar.ebnf`'i güncelleyin; davranış bilinçli olarak gramerden farklıysa
`CONFORMANCE.md` "Referanstan bilinçli sapmalar" bölümüne bir madde ekleyin.
