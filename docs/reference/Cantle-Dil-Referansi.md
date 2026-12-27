# Cantle Dil Referansı — Taslak

> **Belge durumu: TASLAK.** Bu belge, Cantle 0.1 "Kıvılcım" hedefini esas alan bir **dil referansı taslağıdır**; yayımlanmış, kararlı bir standart değildir. Buradaki her karar, proje planındaki (`docs/plan/Cantle-Proje-Plani.md`) kararlarla tutarlıdır. Planın açık bıraktığı noktalar **Taslak karar** veya **Açık soru** olarak açıkça işaretlenmiştir; bu işaretler kaldırılmadan hiçbir ifade "kesinleşmiş" sayılmamalıdır.

| | |
|---|---|
| **Belge** | Cantle Dil Referansı (Taslak) |
| **Dil sürümü** | 0.1 hedefi ("Kıvılcım") — 0.2 ve sonrasına ait bölümler ayrıca işaretlenmiştir |
| **Edition** | `2026` |
| **Kaynak kararlar** | `docs/plan/Cantle-Proje-Plani.md` §4–§19 |
| **Dilbilgisi** | Bu belgenin 3. bölümü ve `docs/reference/grammar.ebnf` (aynı içerik) |
| **Dosya uzantısı** | `.cnt` |
| **Durum** | Taslak — 0.1 yayımına kadar değişebilir |

## İçindekiler

1. [Kapsam, Belgenin Durumu ve Terimler](#bolum-1)
2. [Sözlüksel Yapı](#bolum-2)
3. [Tam EBNF Dilbilgisi](#bolum-3)
4. [Türler](#bolum-4)
5. [Değişkenler, Değişmezlik, Gölgeleme, Kapsam ve Yıkım Sırası](#bolum-5)
6. [Fonksiyonlar](#bolum-6)
7. [İfadeler ve İşleçler](#bolum-7)
8. [Deyimler ve Denetim Akışı](#bolum-8)
9. [Yapılar, Enumlar, Desen Eşleme ve `@derive`](#bolum-9)
10. [Arayüzler, Generikler, Kısıtlar ve Statik Dağıtım](#bolum-10)
11. [Hata Yönetimi](#bolum-11)
12. [Bellek Modeli](#bolum-12)
13. [Modüller ve Paketler](#bolum-13)
14. [Öznitelikler, Test ve Benchmark Sözdizimi](#bolum-14)
15. [C FFI ve `extern "c"`](#bolum-15)
16. [Sürüm 0.1 Dışı ve İleri Sürüm Özellikleri](#bolum-16)
17. [Tanı Kodu Şeması — Taslak](#bolum-17)
18. [Açık Sorular](#bolum-18)
19. [Terimler Sözlüğü (Türkçe–İngilizce)](#bolum-19)
- [Ek A — Uçtan Uca Küçük Örnek](#ek-a)
- [Ek B — Plan Kararlarıyla Tutarlılık Kontrol Listesi](#ek-b)

---

<a id="bolum-1"></a>
## 1. Kapsam, Belgenin Durumu ve Terimler

### 1.1 Amaç ve kapsam

Bu belge, Cantle programlama dilinin **dil referansıdır**: sözdizimini, tür sistemini, bellek modelini ve standart kütüphaneyle olan sözleşme sınırlarını tek bir yerde tanımlar. Amaç, dilin ne olduğunu **kesin ve denetlenebilir** biçimde anlatmaktır; öğretici (tutorial) değildir. Öğretici anlatım "Cantle Kitabı"nın işidir.

Belge şunları kapsar:

- Sözlüksel yapı (kaynak kodun kodlaması, yorumlar, tanımlayıcılar, anahtar sözcükler, değişmezler, işleçler, satır sonu kuralı).
- Dilin tam EBNF dilbilgisi (3. bölüm ve `grammar.ebnf`).
- Türler, değişkenler, fonksiyonlar, ifadeler, deyimler, denetim akışı.
- Yapılar, enumlar, desen eşleme, arayüzler, generikler.
- Hata yönetimi, bellek modeli, modüller ve paketler.
- Öznitelikler, `test`/`bench`/`expect`, C FFI.
- 0.1 kapsamı dışındaki özelliklerin (efektler, `async`, `grad`, GPU, `region`, `any`) yalnızca **dilbilgisindeki yeri ve sürüm işareti**; ayrıntılı anlatım ileri sürümlere bırakılır.
- Tanı kodu şeması (taslak), açık sorular listesi ve terimler sözlüğü.

Belge şunları **kapsamaz**: derleyicinin iç mimarisi (`docs/internals/`), standart kütüphanenin fonksiyon fonksiyon API dokümanı (`cantle doc` ile üretilir), paket kayıt defteri işletimi, kurulum ve araç zinciri yönetimi (`cantleup`).

### 1.2 Belgenin durumu

1. Bu belge bir **taslaktır**. Normatif görünen cümleler bile, 0.1 yayımından önce RFC süreciyle değişebilir.
2. Belge, proje planındaki kararlara **tabidir**. Belge ile plan çelişirse plan esastır ve bu belgede bir düzeltme açılması zorunludur.
3. Planın sessiz kaldığı veya iki farklı örnekle iki farklı şey ima ettiği yerlerde bu belge **karar uydurmaz**; ilgili yeri `Taslak karar (T-xx)` ya da `Açık soru (S-xx)` olarak işaretler ve 18. bölümdeki listeye bağlar.
4. Bu belgedeki Cantle kod örnekleri **tasarım taslağıdır** (plan §5'teki ifadeyle): sözdiziminin ve semantiğin ne olacağını gösterirler; derlenmiş çıktı değildirler. 0.1 derleyicisi hazır olduğunda bu örneklerin conformance testlerine dönüştürülmesi hedeflenir.
5. 0.1'de bulunmayan özellikler için verilen sözdizimi **rezerve edilmiş** sayılır: 0.1 derleyicisi bu yapıları sözdizimi olarak tanır ve "bu özellik 0.1'de yok" anlamında bir tanı üretir (bkz. 16. bölüm).

### 1.3 Normatif dil

Bu belgede kullanılan normatif terimler aşağıdaki anlamlardadır (RFC 2119/8174 geleneğine benzer, ancak bu belgeye özgü Türkçe karşılıklarla):

| Terim | Anlamı |
|---|---|
| **zorunludur** | Uyumlu bir derleyici bu kuralı uygulamak zorundadır; ihlal, derleme zamanı hatasıdır (aksi belirtilmedikçe). |
| **zorunlu değildir** | Bu kural bir hatayı zorunlu kılmaz; uyumlu derleyiciler farklı davranabilir. |
| **önerilir** | Kural ihlali hata değildir; ancak uyumlu araçların (biçimlendirici, lint) uyarı üretmesi beklenir. |
| **önerilmez** | Kullanımı teşvik edilmez; lint uyarısı üretilebilir (ör. `L0xxx`). |
| **yasaktır** | Kural ihlali, tanımlı davranışın dışına çıkar (derleme hatası ya da `unsafe` içinde tanımsız davranış). |
| **olabilir / yapılabilir** | İsteğe bağlı davranış; uyumluluk için zorunlu değildir. |
| **tanımsız davranış (UB)** | Yalnızca `unsafe` bağlamında mümkündür; derleyici hiçbir şey garanti etmez. Güvenli alt kümede UB **yasaktır**. |

Bir kuralın "hata" olarak işaretlendiği her yerde, ilgili tanı kodu 17. bölümdeki şemadan seçilir. Tanı kodları bu belgede **taslaktır**; 0.1'de "tanı testleri" (golden tests) ile sabitlenecektir.

### 1.4 Sürüm işaretleri

Bu belgede bir özelliğin hangi sürümde geldiğini göstermek için aşağıdaki işaretler kullanılır. Sürüm sırası plandaki yol haritasına (plan §19.1) birebir uyar.

| İşaret | Anlamı |
|---|---|
| *(işaretsiz)* | Cantle 0.1 "Kıvılcım" kapsamındadır. |
| **[0.2]** | 0.2: `region`/`Arena`/`Id`, `any` dinamik arayüzler, `wasm` hedefi, C++ köprüsü, `extern "js"`, paket kayıt defteri (alfa). |
| **[0.3]** | 0.3: `async`/`await`, aktörler, `Send`/`Sync`, `Mutex`, ilişkili türler, `impl Arayüz`, `Cell`, `BTreeMap`, Cantle Miri, `block { }`, `par for ... reduce`. |
| **[0.4]** | 0.4: tensörler, `grad` efekti, GPU (`@gpu`, SPIR-V), Python köprüsü, WASM Component Model. |
| **[0.5]** | 0.5: Cantle UI, `no_std` benzeri mod, `io` efekti değerlendirmesi, Node.js köprüsü, `Float8`, `Layout`, `@tile`. |
| **[0.6]** | 0.6: oyun katmanı, JVM/.NET köprüleri. |
| **[0.7]** | 0.7: mobil hedefler. |

**Taslak karar (T-01):** 0.1 dilbilgisi, ileri sürüm anahtar sözcüklerini (`any`, `region`, `actor`, `async`, `await`, `with`, `par`, `reduce`) **rezerve eder**. Yani bu sözcükler 0.1'de tanımlayıcı olarak kullanılamaz; 0.1 derleyicisi bu yapıları gördüğünde sözdizimsel olarak tanır ve "0.1'de kullanılamaz" tanısı üretir. Gerekçe: ileri sürümlerin dilbilgisini 0.1 ile çakışmadan ekleyebilmek.

### 1.5 Kod örnekleri

Kod örnekleri şu kurallarla yazılmıştır:

- `cnt` etiketli bloklar **geçerli sözdizimi** gösterir. İçlerindeki `// HATA` yorumu, örneğin **derleyicinin reddettiği** bir satırı işaretler (sözdizimi doğru, anlam hatalıdır).
- `cnt,gecersiz` etiketli bloklar **bilerek sözdizimi hatası** içerir; bunlar dilbilgisi tarafından kabul edilmemelidir.
- `text` etiketli bloklar tanı çıktısı, terminal komutu veya yapılandırma dosyasıdır.
- Örneklerdeki `...` yerine, taslakta `todo()` (henüz yazılmamış gövde) kullanılır. `todo()` çağrısı 0.1'de `panic("henüz yazılmadı")` eşdeğeridir.
- Örnekler, planın örneklerindeki adlandırmayı (Türkçe tanımlayıcılar) korur; adlandırma kuralları için bkz. 2.3.

### 1.6 Terimler

Bu belgede geçen temel terimler aşağıda kısaca tanımlanmıştır; tam liste 19. bölümdedir.

- **Değer semantiği:** Bir değerin atanması, geçirilmesi veya döndürülmesi mantıksal olarak kopyadır; koleksiyonlarda bu kopya copy-on-write ile O(1)'dir (12.6).
- **Ödünç (borrow):** Bir değere sahiplik almadan, geçici olarak erişme; `let` parametresi salt-okunur ödünçtür (12.5).
- **Ömür (lifetime):** Bir ödüncün geçerli olduğu kod bölgesi. Cantle'de ömür **yazılmaz**; derleyici çıkarır (12.11).
- **Taşıma (move):** Sahipliğin bir değişkenden diğerine devredilmesi; kaynak değişken "taşındı" olarak işaretlenir (12.4).
- **Monomorfizasyon:** Generik bir fonksiyonun her somut tür için ayrı kopyasının üretilmesi; statik dağıtımın temeli (10.6).
- **Efekt:** Fonksiyon imzasında görünen yetenek (`async`, `grad`, `io`); 0.1'de yoktur (7.12, 16.2).
- **Öznitelik:** `@noalloc` gibi, öğeye bağlanan meta veri (14.1).
- **Taslak karar (T-xx):** Planın açık bıraktığı, bu belgenin geçici olarak karara bağladığı nokta.
- **Açık soru (S-xx):** Planın açık bıraktığı ve bu belgenin karara bağlamadığı nokta; 18. bölümde listelenir.

### 1.7 Uyumluluk

1. **Uyumlu derleyici**, bu belgenin 2., 3. ve 4.–15. bölümlerindeki normatif kuralları uygulamak zorundadır. Herhangi bir `cnt` örneğini (geçerli olduğu belirtilenleri) reddeden derleyici uyumlu değildir.
2. **Uyumlu biçimlendirici** (`cantle fmt`), dilbilgisinin izin verdiği her programı tek bir kanonik biçime dönüştürmek zorundadır; bu biçim satır sonu kuralına (2.7) uyar ve noktalı virgül üretmez.
3. **Uyumlu lint** (`cantle lint`), en azından `L0xxx` kodlu kuralları (17.6) uygular.
4. Bir derleyici, bu belgede tanımlı olmayan **ek sözdizimi kabul edemez**. (Uzantılar yalnızca RFC ile, dile eklenerek gelir; makro yoktur.)
5. Bir derleyici, bu belgede **tanımlı olan sözdizimini reddedemez**; tek istisna, sürüm işareti bu sürümün kapsamı dışında olan yapılardır (16. bölüm).

---

<a id="bolum-2"></a>
## 2. Sözlüksel Yapı

Bu bölüm, kaynak kodun karakter dizisinden belirteçlere (token) nasıl ayrıldığını tanımlar. Sözlüksel yapı, 3. bölümdeki dilbilgisinin terminal sınıflarını (büyük harfli adlar) besler.

### 2.1 Kaynak kodun kodlaması

- Kaynak dosyaları **UTF-8** ile kodlanmak zorundadır. Geçersiz UTF-8 dizisi, sözlüksel bir hatadır (`E00xx`).
- Dosyanın başında bir UTF-8 BOM (`U+FEFF`) bulunabilir; derleyici onu yok sayar. (Taslak karar (T-02): BOM'a izin verilir; biçimlendirici BOM yazmaz.)
- Satır sonları `LF` (`\n`), `CRLF` (`\r\n`) veya `CR` (`\r`) olabilir; hepsi tek bir satır sonu sayılır. Biçimlendirici `LF` yazar.
- Dosya uzantısı `.cnt`'dir. Kaynak dosya adları `snake_case.cnt` olarak yazılır (önerilir).
- Kaynak dosyada `U+0000` (NUL) karakteri bulunamaz; bulunması hatadır.
- Girinti ve boşluklar **anlamlı değildir** (dil, girintiye duyarlı değildir). Sekme (`U+0009`) karakteri boşluk sayılır; biçimlendirici girintiyi dört boşlukla yazar (önerilir).
- Diğer Unicode boşluk karakterleri (`U+00A0`, `U+200B` vb.) kaynak kodda boşluk **sayılmaz**; kullanılmaları hatadır (`E00xx`). Bu, kopyala-yapıştır kaynaklı görünmez hataları önlemek içindir.

### 2.2 Yorumlar

Dört tür yorum vardır:

| Biçim | Ad | Anlamı |
|---|---|---|
| `// metin` | satır yorumu | Satır sonuna kadar yok sayılır. |
| `/// metin` | doküman yorumu | Kendisinden **sonra gelen öğeye** bağlanır; `cantle doc` bu yorumdan doküman üretir. |
| `//! metin` | modül doküman yorumu | Dosyanın (modülün) başına yazılır; modülün dokümanıdır. |
| `/* metin */` | blok yorumu | Birden çok satıra yayılabilir; **iç içe** geçebilir (`/* a /* b */ c */` tek yorumdur). |

Kurallar:

- Yorumlar, belirteç ayırıcıdır: `let/*x*/a = 1` ile `let a = 1` aynı belirteç dizisini üretir. Ancak bir yorumun iki belirteci **birleştirmediği** zorunludur: `a/*x*/b` iki ayrı `IDENT`'tır, `ab` değildir.
- `/*` ile başlayan bir yorum dosya sonuna kadar kapanmazsa hatadır (`E00xx`).
- Doküman yorumları (`///`, `//!`) yalnızca öğe başında (özniteliklerden önce veya sonra) anlamlıdır; deyim içinde `///` sıradan bir satır yorumu gibi davranır (Taslak karar (T-03)).
- Derleyici yorumları **kaybetmez**: ayrıştırıcı kayıpsız (lossless) bir CST üretir (plan §13.2); biçimlendirici ve LSP yorumları korur.
- `@fmt(ignore)` özniteliği, bir öğenin biçimlendiricinin dokunmayacağı biçimde kalmasını sağlar (14.4).

```cnt
// Satır yorumu: bu satır yok sayılır.

/// İki nokta arasındaki Öklid uzaklığını hesaplar.
/// `diger` ile `self` aynı türdendir.
fn uzaklik(self, diger: Nokta) -> Float {
    let dx = self.x - diger.x
    let dy = self.y - diger.y
    (dx * dx + dy * dy).sqrt()
}

/* Blok yorumu
   /* iç içe yorum */
   hâlâ aynı yorumun içindeyiz */
fn sabit() -> Int { 42 }
```

### 2.3 Tanımlayıcılar

Bir tanımlayıcı (`IDENT`), Unicode `XID_Start` (veya `_`) ile başlayan ve `XID_Continue` karakterleriyle devam eden bir dizidir. Türkçe harfler (`ç, ğ, ı, İ, ö, ş, ü` ve büyük karşılıkları) `XID_Start`/`XID_Continue` kapsamındadır ve tanımlayıcıda kullanılabilir.

Kurallar:

- Tanımlayıcılar **büyük/küçük harfe duyarlıdır**: `deger` ile `Deger` farklı adlardır.
- Karşılaştırma, **Unicode NFC** biçimine göre yapılır. Kaynak NFC'de değilse derleyici normalize eder ve bir uyarı üretir (Taslak karar (T-04)). Örneğin `İ` (U+0130) tek karakter olarak yazılmalıdır; `I` + birleşen nokta dizisiyle yazılmamalıdır.
- Tek başına `_` bir tanımlayıcı **değildir**; joker desendir (9.6). `_gecici`, `__ic` gibi alt çizgiyle başlayan adlar tanımlayıcıdır; ancak alt çizgiyle başlayan adlar "iç kullanım" sayılır ve genel (public) API'de önerilmez.
- Anahtar sözcükler tanımlayıcı olarak kullanılamaz. Bağlamsal anahtar sözcükler (`mut`, `null`, `borrow`) yalnızca kendi bağlamlarında anahtar sözcük sayılır; diğer yerlerde tanımlayıcı olabilirler (ör. `let borrow = 1` geçerlidir; `let null = 1` geçersizdir çünkü `null` bir değişmezdir — bkz. 2.4).
- Bir tanımlayıcının uzunluğu en fazla 255 Unicode skaler değeri olabilir (Taslak karar (T-05)).

**Adlandırma kuralları (önerilir; biçimlendirici/lint denetler):**

| Öğe | Biçim | Örnek |
|---|---|---|
| Türler (`struct`, `enum`, `interface`) | `CamelCase` | `Nokta`, `Dikdörtgen`, `FsError` |
| Fonksiyonlar, metotlar, değişkenler, alanlar, modüller | `snake_case` | `uzaklik`, `kare_adimi`, `toplam_alan` |
| Sabitler (`const`) | `UPPER_SNAKE` | `MAKS_GENISLIK`, `PI` |
| Tür parametreleri | kısa `CamelCase` (tek harf yaygın) | `T`, `K`, `V`, `E` |
| Const generik parametreleri | kısa `CamelCase` | `N`, `M`, `K`, `B` |
| Paket adları | `kebab-case` | `cantle-web`, `web-sunucu` |
| Dosya adları | `snake_case.cnt` | `ilk_satir.cnt` |

Türkçe adlandırmada büyük/küçük harf katlama **İngilizce kurallara göre değil, dilin kendi harflerine göre** yapılır: `Dikdörtgen` doğrudur, `DikDörtgen` önerilmez (öneri düzeyinde; hata değildir).

### 2.4 Anahtar sözcükler

Aşağıdaki tablo, dilin tüm rezerve sözcüklerini sürüm işaretleriyle listeler. "Bağlamsal" olarak işaretlenen sözcükler yalnızca belirtilen bağlamda anahtar sözcüktür.

**0.1'de etkin anahtar sözcükler:**

| Sözcük | Kullanıldığı yer |
|---|---|
| `fn` | Fonksiyon, metot, arayüz metodu, `extern` fonksiyonu tanımı |
| `let` | Değişmez değişken bağlaması; salt-okunur ödünç parametresi/dönüşü (`let Nokta`) |
| `var` | Değiştirilebilir değişken bağlaması |
| `struct` | Yapı tanımı |
| `enum` | Enum tanımı |
| `interface` | Arayüz tanımı |
| `impl` | Uygulama bloğu (içsel metotlar veya arayüz uygulaması) |
| `const` | Sabit tanımı; const generik parametresi (`const N: Nat`) |
| `type` | Tür takma adı; ilişkili tür (0.3) |
| `use` | İçe aktarma |
| `mod` | Modül bildirimi |
| `pub` | Görünürlük (genel) |
| `if` | Koşul ifadesi; `if let`; match guard'ı |
| `else` | `if`/`else` dalı |
| `match` | Desen eşleme ifadesi |
| `while` | Koşullu döngü |
| `for` | `for ... in` döngüsü |
| `in` | `for` ve `par for` bağlaması |
| `loop` | Sonsuz döngü (taslak — bkz. 8.4, T-12) |
| `return` | Erken dönüş |
| `break` | Döngüden çıkış |
| `continue` | Döngünün sonraki yinelemesi |
| `true`, `false` | Boolean değişmezleri |
| `self` | Alıcı (metot) |
| `unsafe` | Güvenli olmayan blok/fonksiyon |
| `extern` | Yabancı (C ABI) blok veya fonksiyon |

**Bağlamsal anahtar sözcükler (0.1):**

| Sözcük | Bağlamı |
|---|---|
| `mut` | Yalnızca `*mut T` işaretçi türünde ve `&mut x` ödünç ifadesinde. Başka yerde tanımlayıcıdır. |
| `null` | Yalnızca ham işaretçi değişmezi olarak, `unsafe` içinde (2.5.8). Başka yerde tanımlayıcıdır. |
| `borrow` | Yalnızca metot alıcısında (`borrow self`), 6.5 ve Açık soru S-02. |

**0.2 ve sonrası (0.1'de rezerve; dilbilgisine dâhil, derleyici reddeder):**

| Sözcük | Sürüm | Kullanıldığı yer |
|---|---|---|
| `any` | 0.2 | Dinamik arayüz türü: `any Alan` |
| `region` | 0.2 | Bölge ifadesi: `region g { ... }` |

**0.3 ve sonrası (0.1'de rezerve):**

| Sözcük | Sürüm | Kullanıldığı yer |
|---|---|---|
| `actor` | 0.3 | Aktör tanımı |
| `async` | 0.3 | Eşzamansız fonksiyon/efekt |
| `await` | 0.3 | Görev sonucu bekleme (önek işleci) |
| `with` | 0.3 | Efekt cümlesi: `-> T with async` |
| `par` | 0.3 | Paralel `for` döngüsü |
| `reduce` | 0.3 | `par for ... reduce` indirgemesi |

**Notlar:**

- `c`, `system`, `js` **anahtar sözcük değildir**: bunlar `extern "c"` gibi ABI adları olarak **metin değişmezi** içinde yazılır (15.2).
- `io`, `grad` efekt adlarıdır ve sıradan tanımlayıcıdır; yalnızca `with` cümlesinden sonra özel anlam kazanırlar (16.2). `py` de bir öznitelik argümanıdır (`@export(py)`), anahtar sözcük değildir.
- 0.1'de bu rezerve sözcükleri tanımlayıcı olarak kullanmak sözdizimi hatasıdır (`E00xx`); 0.2/0.3 yapılarını yazmak ise "bu sürümde desteklenmiyor" tanısı üretir (16.5).

### 2.5 Değişmezler

#### 2.5.1 Tamsayı değişmezleri

| Biçim | Örnek | Değer |
|---|---|---|
| Onluk | `0`, `42`, `1_000_000` | 10 tabanında |
| Onaltılık | `0xFF`, `0xdead_beef` | 16 tabanında |
| Sekizlik | `0o755` | 8 tabanında |
| İkilik | `0b1010_0110` | 2 tabanında |

- Alt çizgi `_` yalnızca **ardışık basamaklar arasında** bulunabilir: `1_000` geçerlidir; `_1`, `1_`, `1__0`, `0x_FF` geçersizdir (sözdizimi hatası).
- Sıfır öneki onluk sayıyı sekizlik yapmaz: `0123` onluk `123`'tür (C'deki gibi sekizlik değildir).
- **Tür son eki (taslak karar T-06):** Sayısal değişmezler isteğe bağlı bir tür son eki alabilir: `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`. Örnek: `42u8`, `0xFFu32`, `1_000i64`. Son ek, değişmezin türünü sabitler; değer o türün aralığına sığmazsa derleme hatasıdır.
- **Varsayılan tür:** Son ek yoksa ve bağlam bir tür belirlemiyorsa tamsayı değişmezi `Int` (i64) türündedir (Taslak karar (T-07); bkz. Açık soru S-10).
- Değer, hedef türün aralığına sığmazsa derleme hatasıdır (`E02xx`).

#### 2.5.2 Ondalık (kayan noktalı) değişmezler

- Biçim: `1.0`, `3.14159`, `1_000.5`, `1e-3`, `2.5E+10`, `1.0f32`.
- Ondalık nokta iki tarafta da basamak ister: `1.` ve `.5` geçersizdir. `1.0` yazılır.
- Üs gösterimi (`e`/`E`, isteğe bağlı `+`/`-`) ondalık noktasız da kullanılabilir: `1e9`.
- **Tür son eki (taslak karar T-08):** `f32` veya `f64`. Son ek yoksa ve bağlam belirlemiyorsa tür `Float` (f64)'tür.
- `Float32` için son ek `f32`'dir: `let x = 1.0f32`. (Plan `Float32` tür adını kullanır; son ek küçük harftir.)

#### 2.5.3 Boolean değişmezleri

`true` ve `false` — tür `Bool`.

#### 2.5.4 Karakter değişmezleri

- Biçim: `'a'`, `'ğ'`, `'İ'`, `' '`, `'\n'`.
- Tek tırnak içinde **tam olarak bir** Unicode skaler değeri bulunur. Boş karakter değişmezi `''` geçersizdir; birden çok skaler değer (`'ab'`) geçersizdir.
- Kaçış dizileri (2.5.6) karakter değişmezinde de kullanılabilir: `'\''`, `'\\'`, `'\u{1F600}'`.
- Tür `Char`'dır (4.4).

#### 2.5.5 Metin değişmezleri ve enterpolasyon

- Biçim: çift tırnak içinde `"..."` — UTF-8, tür `String`.
- Kaçış dizileri: bkz. 2.5.6.
- **Enterpolasyon:** Metin içinde `{ifade}` yazıldığında `ifade` değerlendirilir ve biçimlendirilir (7.11). Örnek: `"Merhaba, {ad}!"`, `"Toplam: {a + b}"`, `"Uzaklık: {a.uzaklik(b)}"`.
- **Biçim belirteci:** `{ifade:belirteç}` ile biçim denetimi verilir: `"{x:>8.2}"` (sağa yasla, genişlik 8, 2 ondalık). Tam tablo 7.11'dedir.
- **Kaçışlı süslü parantez (taslak karar T-09):** Metinde düz `{` veya `}` yazmak için `{{` ve `}}` kullanılır; ya da `\{`, `\}`.
- Metin değişmezi birden çok satıra yayılabilir; içindeki satır sonları metne aynen girer (LF/CRLF kaynakta tek `\n` sayılır).
- Enterpolasyonda `ifade` **herhangi bir ifade** olabilir; ancak `:` biçim belirteci başlattığı için ifade içinde iki nokta üst üste kullanılamaz (üçlü işleç zaten yoktur, 7.1).
- Enterpolasyon yalnızca **metin** değişmezlerinde çalışır; ham metinlerde çalışmaz.

```cnt
use std.io.print

fn main() {
    let ad = "dünya"
    let yas = 7
    print("Merhaba, {ad}! Yaş: {yas}")
    print("Ondalık: {3.14159:>8.2}")
    print("Süslü parantez: {{ ve }}")
}
```

#### 2.5.6 Kaçış dizileri

| Kaçış | Anlamı |
|---|---|
| `\n` | Satır sonu (U+000A) |
| `\r` | Satır başı (U+000D) |
| `\t` | Sekme (U+0009) |
| `\\` | Ters bölü |
| `\"` | Çift tırnak (metin içinde) |
| `\'` | Tek tırnak (karakter içinde) |
| `\0` | NUL (U+0000) — yalnızca metin/karakter verisinde, kaynak kodda değil |
| `\xHH` | İki onaltılık basamakla verilen bayt (U+0000–U+00FF) |
| `\u{H...}` | 1–6 onaltılık basamakla Unicode skaler değeri (`\u{1F600}`) |
| `\{`, `\}` | Enterpolasyon kaçışı: düz süslü parantez (T-09) |

Bilinmeyen bir kaçış (`\q`) sözlüksel hatadır. `\u{...}` içindeki değer bir Unicode skaler değeri olmak zorundadır (vekil çiftleri `U+D800–U+DFFF` kabul edilmez).

#### 2.5.7 Ham metin değişmezleri

- Biçim: `r"..."` veya `r###"..."###` — `r` ile açılan, ardından 0–255 adet `#` ve `"`, içerik, kapanışta aynı sayıda `#` ve `"`.
- Ham metinde **kaçış dizisi yoktur** ve **enterpolasyon yoktur**; içerik olduğu gibi alınır. Kapanış dizisi (`"###`) içerikte geçmiyorsa metin biter.
- Çok satırlı ham metinler (gömülü C kodu, regex, JSON) için tasarlanmıştır.

```cnt
let c_kodu = r#"printf("%d\n", x);"#
let json = r#"{"ad": "Cantle", "surum": 1}"#
```

#### 2.5.8 `null`

`null`, yalnızca ham işaretçi (`*T`, `*mut T`) türünde bir değişmezdir ve **yalnızca `unsafe` bağlamında** yazılabilir. Güvenli kodda boşluk `Option<T>` ile temsil edilir (4.10). `null`'ı güvenli bağlamda kullanmak derleme hatasıdır (`E02xx`).

```cnt
unsafe fn sifirla(p: *mut Int) {
    if p != null { *p = 0 }
}
```

### 2.6 İşleçler ve noktalama

Aşağıdaki tablo, dildeki tüm işleç ve noktalama belirteçlerini verir. Öncelik ve birleşim kuralları 7.2'dedir.

| Belirteç | Ad | Kullanım |
|---|---|---|
| `+` | Toplama / tekli artı | `a + b`, `+x` |
| `-` | Çıkarma / tekli eksi / negatif değişmez | `a - b`, `-x`, `-1` |
| `*` | Çarpma / ham işaretçi / deref | `a * b`, `*T`, `*p` |
| `/` | Bölme | `a / b` |
| `%` | Kalan | `a % b` |
| `==`, `!=` | Eşitlik / eşitsizlik | `a == b` |
| `<`, `<=`, `>`, `>=` | Sıralama | `a < b` |
| `&&` | Mantıksal ve (kısa devre) | `a && b` |
| `\|\|` | Mantıksal veya (kısa devre) / boş kapanış | `a \|\| b`, `\|\| ifade` |
| `!` | Mantıksal değil | `!a` |
| `&` | Bit düzeyi ve / ödünç işareti (inout çağrı) / adres alma | `a & b`, `f(&x)`, `&ham` |
| `\|` | Bit düzeyi veya / kapanış çubuğu / desen ayırıcı | `a \| b`, `\|x\| x`, `A \| B` |
| `^` | Bit düzeyi özel veya | `a ^ b` |
| `~` | Bit düzeyi değil (tekli) | `~a` |
| `<<`, `>>` | Bit kaydırma | `a << 2`, `a >> 1` |
| `=` | Atama / bağlama / varsayılan değer | `x = 1`, `let x = 1`, `ad: String = "a"` |
| `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `\|=`, `^=`, `<<=`, `>>=` | Bileşik atama | `x += 1` |
| `.` | Alan/metot erişimi / modül yolu | `a.x`, `a.uzaklik()`, `.kart`, `std.io.print` |
| `::` | İlişkili öğe / enum varyantı ayırıcı (tür düzeyi) | `List::new`, `Durum::Baslangic` (taslak, T-38) |
| `,` | Ayırıcı | `f(a, b)` |
| `:` | Tür belirtimi / adlandırılmış argüman / etiket | `x: Int`, `f(a: 1)`, `'etiket:` |
| `->` | Dönüş türü / fonksiyon türü | `fn f() -> Int`, `(A) -> B` |
| `=>` | Match kolu oku | `Some(x) => x` |
| `..<` | Aralık (bitiş hariç) | `0..<n` |
| `..=` | Aralık (bitiş dâhil) | `0..=n` |
| `..` | Kalan alan/öğe deseni | `Listele { limit, .. }` |
| `?` | Hata yayma işleci / dinamik boyut | `f()?`, `Tensor<Float32, [?]>` |
| `@` | Öznitelik / desen bağlama | `@derive(...)`, `x @ 1..=5` |
| `_` | Joker desen / kullanılmayan bağlama | `let _ = f()` |
| `'` | Etiket (döngü etiketi) | `'dis: while ...` |
| `(`, `)` | Gruplama / çağrı / demet / tür | `f(x)`, `(A, B)` |
| `[`, `]` | Dizi / indeksleme / biçim | `a[0]`, `[1, 2]`, `[M, N]` |
| `{`, `}` | Blok / gövde / biçim | `fn f() { }` |
| `;` | **Yoktur** | Noktalı virgül dilbilgisinde yoktur (2.7). |

### 2.7 Satır sonları ve noktalı virgül kuralı

Cantle'de bloklu sözdizimi vardır ve **noktalı virgül yoktur**; deyimleri satır sonu ayırır (plan §5.2). Bu bölüm, satır sonunun ne zaman "deyim ayırıcı" sayıldığını kesinleştirir. Bu kurallar taslaktır (Taslak karar (T-10)) ve 0.1'de conformance testleriyle sabitlenecektir.

**Temel kural:** Bir blok (`{ ... }`) içinde, iki deyim arasında en az bir satır sonu bulunmak **zorundadır**. Noktalı virgül kullanmak sözdizimi hatasıdır (`E00xx`); biçimlendirici asla noktalı virgül yazmaz.

**Satır sonunun yok sayıldığı (bastırıldığı) durumlar:**

1. **Parantez ve köşeli parantez içinde:** `(...)` ve `[...]` içindeki satır sonları yok sayılır. Böylece argüman listeleri, demetler, dizi değişmezleri ve biçim listeleri birden çok satıra bölünebilir.
2. **Süreklilik belirteçlerinden sonra:** Aşağıdaki belirteçlerden hemen sonra gelen satır sonu yok sayılır (ifade sonraki satırda sürer):
   - ikili işleçler: `+ - * / % == != < <= > >= && || & | ^ << >>`;
   - `,`, `:`, `->`, `=>`, `=`, bileşik atama işleçleri;
   - `.`, `::`, `(`, `[`, `@`;
   - anahtar sözcükler: `in`, `if`, `match`, `let`, `var`, `return`, `with`, `else`;
   - kapanış çubuğu `|` (kapanış parametrelerinin sonu);
   - `..<`, `..=`, `..`, `?`.
3. **Süreklilik belirteçlerinden önce:** Satır sonu `.` veya `else` belirtecinden hemen önce geliyorsa yok sayılır. Yani zincirleme metot çağrıları ve `else` satır başında yazılabilir.
4. **Yorum içeren satırlar:** Yalnızca yorum ve boşluk içeren satırlar satır sonu sayılmaz; ardışık satır sonları tek bir `NL` belirtecine indirgenir.
5. **Blok başı ve sonu:** `{`'den hemen sonra ve `}`'den hemen önce gelen satır sonları yok sayılır.

**Önemli ayrım — blok içindeki parantez:** Bir `{ ... }` bloğu içindeyken parantezlerin içindeki satır sonları yok sayılsa bile, blok düzeyindeki satır sonları **her zaman** ayırıcıdır. Örneğin aşağıdaki kapanış, parantez içinde olsa bile iki ayrı deyim içerir:

```cnt
let cizim = Canvas(size: (240, 140), on_draw: |g| {
    g.clear(theme.background)
    g.line((12.0, 12.0), (228.0, 128.0), stroke: Stroke(width: 2, color: theme.accent))
})
```

**Koşul ve blok ayrımı:** `if`, `while`, `for` başlıklarındaki koşuldan sonra gelen `{` bir **blok** başlatır; struct değişmezi değildir (3.3). Koşul ifadesinde struct değişmezi kullanmak için parantez gerekir: `if (Nokta { x: 1.0, y: 2.0 }).x > 0.0 { ... }`.

**Aynı satırda birden çok deyim yasaktır:** `let a = 1 let b = 2` sözdizimi hatasıdır. `let a = 1; let b = 2` de hatadır. Tek satırlık bloklar geçerlidir: `fn kare(x: Int) -> Int { x * x }`, `if x < 0 { return 0 }`.

### 2.8 Sözlüksel çözümleme (en uzun eşleşme) ve belirsizlikler

Derleyici, belirteçleri **en uzun eşleşme** (maximal munch) kuralıyla üretir; ancak birkaç yerde bağlam devreye girer:

| Durum | Kural |
|---|---|
| `>>` | İfade bağlamında kaydırma işlecidir (`a >> 1`). Tür/generik argüman listesi bağlamında `>` `>` olarak ikiye ayrılır: `List<List<Int>>` geçerlidir. Ayrım, sözdizimi ağacı kurulurken (açı derinliği sayılarak) yapılır; bu, ayrıştırıcının sözlüksel belirteci bölmesini gerektiren tek yerdir (3.3). |
| `\|` ve `\|\|` | İfade **başında** `\|` bir kapanış başlatır (`\|x\| x + 1`); `\|\|` boş kapanış başlatır (`\|\| 1`). İfade ortasında `\|\|` mantıksal veya, `\|` bit düzeyi veya işlecidir. Desen bağlamında `\|` "veya deseni" ayırır. |
| `'` | Bir karakter değişmezi (`'a'`, `'\n'`) ya da bir döngü etiketi (`'dis:`) başlatır. `'` sonrası tek karakter + `'` ise karakter; `'` + tanımlayıcı + `:` ise etikettir. |
| `.` ve `..` | En uzun eşleşme: `..=` ve `..<` önce denenir; sonra `..`; en son `.` ve `.` ardından sayı (demet erişimi `t.0`). `0..<n` doğru yazımdır; `0.. < n` değildir. |
| `.` ardından tamsayı | `demet.0` demet öğesi erişimidir. `x.0` ile `0.5` çakışmaz: `0.5` bir ondalık değişmezdir, `x.0` erişimdir. |
| `-` ardından sayı | `-1` bir **negatif değişmez** değil, tekli eksi uygulanmış `1`'dir (istisna: desenlerde `-1` tek bir negatif tamsayı deseni sayılır, 9.6). |
| `r"` | `r` harfi hemen `"` veya `#` ile geldiğinde ham metin başlar; `r` tek başına tanımlayıcıdır. |
| Anahtar sözcükler | Anahtar sözcük, tanımlayıcının öneki olsa bile bölünmez: `iff` bir tanımlayıcıdır, `if f` değildir. |
| `/*` | `/` ardından `*` geldiğinde yorum başlar; `a/*b` bölme değildir. `a / *p` (bölme ve deref) için boşluk gerekir. |

---

<a id="bolum-3"></a>
## 3. Tam EBNF Dilbilgisi

### 3.1 Notasyon

Dilbilgisi, genişletilmiş Backus–Naur biçimi (EBNF) ile yazılmıştır:

| Yazım | Anlamı |
|---|---|
| `=`, `;` | Kural tanımı ve kural sonu |
| `\|` | Seçenek |
| `{ x }` | Sıfır veya daha çok `x` |
| `[ x ]` | Sıfır veya bir `x` |
| `( x )` | Gruplama |
| `"x"` | Sözlüksel belirteç (terminal) |
| `BÜYÜK` | Sözlüksel belirteç sınıfı (`IDENT`, `INT_LIT`, `NL` …) |
| `(* ... *)` | Yorum |

Terminal sınıfları (`IDENT`, `INT_LIT`, `FLOAT_LIT`, `STRING_LIT`, `RAW_STRING_LIT`, `CHAR_LIT`, `LABEL`, `NL`) 2. bölümde tanımlanmıştır. Dilbilgisindeki `NL`, 2.7'deki bastırma kurallarından **sonra** üretilen "deyim ayırıcı satır sonu" belirtecidir.

### 3.2 Dilbilgisi

Aşağıdaki blok, `docs/reference/grammar.ebnf` dosyasının **birebir aynısıdır**; iki kopya her değişiklikte birlikte güncellenmek zorundadır.

```ebnf
(* ============================================================================
   Cantle — Dilbilgisi (EBNF)
   Sürüm: taslak 0.1 (Cantle 0.1 "Kıvılcım" hedefi)
   Belge:  Cantle Dil Referansı Taslağı, Bölüm 3
   ----------------------------------------------------------------------------
   NOTASYON
     =        tanımlama
     ;        kural sonu
     |        seçenek
     { x }    sıfır veya daha çok x
     [ x ]    sıfır veya bir x
     ( x )    gruplama
     "x"      sözcüksel belirteç (terminal)
     BÜYÜK    sözlüksel belirteç sınıfı (aşağıdaki terminal tablosuna bakın)

   SÖZLÜKSEL BELİRTEÇ SINIFLARI (düzenli ifadeyle)
     IDENT            Unicode XID_Start (veya "_") ile başlayan, XID_Continue
                      karakterleriyle süren tanımlayıcı. Kaynak NFC biçiminde
                      olmalıdır. Örnek: deger, ışık, Dikdörtgen, Çıkış.
     INT_LIT          [0-9] ( [0-9_]* [0-9] )?
                      | "0x" [0-9a-fA-F] ( [0-9a-fA-F_]* [0-9a-fA-F] )?
                      | "0o" [0-7] ( [0-7_]* [0-7] )?
                      | "0b" [01] ( [01_]* [01] )?
                      ardından isteğe bağlı tür son eki:
                      ("i8"|"i16"|"i32"|"i64"|"u8"|"u16"|"u32"|"u64")
     FLOAT_LIT        [0-9] [0-9_]* "." [0-9] ( [0-9_]* [0-9] )?
                      [ ("e"|"E") ["+"|"-"] [0-9] ( [0-9_]* [0-9] )? ]
                      | [0-9] [0-9_]* ("e"|"E") ["+"|"-"] [0-9] ( [0-9_]* [0-9] )?
                      ardından isteğe bağlı tür son eki: ("f32"|"f64")
     STRING_LIT       "..." — kaçış dizileri ve {ifade} enterpolasyonu içerir
     RAW_STRING_LIT   r"..." veya r###"..."### (0-255 adet "#"; enterpolasyon yok)
     CHAR_LIT         'c' veya kaçış dizisi; tek Unicode skaler değeri
     LABEL            "'" IDENT — yalnızca 'etiket: ve break/continue bağlamında
     NL               bir veya daha çok satır sonu (yalnızca 2.7'deki bastırma
                      kurallarından sonra üretilir; ardışık satır sonları ve
                      yalnızca yorum içeren satırlar tek NL olur)
     EOF              dosya sonu

   ANAHTAR SÖZCÜKLER (terminal olarak yazılmıştır)
     fn let var struct enum interface impl const type use mod pub
     if else match while for in loop return break continue
     true false self unsafe extern
     -- 0.2 ve sonrası (bu taslakta dilbilgisine dahildir, derleyici reddeder):
     any region
     -- 0.3 ve sonrası:
     actor async await with par reduce
     -- bağlamsal anahtar sözcükler: mut, null, borrow
     -- (ABI adları "c", "system", "js" birer metin değişmezidir; efekt
     --  adları io, grad ve öznitelik adı py sıradan tanımlayıcıdır)

   YORUM
     // ... satır sonuna kadar            (yorum)
     /// ... doküman yorumu              (öğeye bağlanır)
     //! ... modül doküman yorumu
     /* ... */ iç içe blok yorum
   ============================================================================ *)

(* ---------------------------------------------------------------- Program -- *)

program        = nls [ item { NL item } ] nls ;
nls            = { NL } ;

item           = { attribute nls } item_kind ;

item_kind      = fn_item
               | struct_item
               | enum_item
               | interface_item
               | impl_item
               | const_item
               | type_item
               | use_item
               | mod_item
               | extern_block
               | test_item
               | bench_item
               | actor_item ;

attribute      = "@" IDENT [ "(" [ attr_args ] ")" ] ;
attr_args      = attr_arg { "," attr_arg } [ "," ] ;
attr_arg       = [ IDENT ":" ] ( IDENT | literal | "-" INT_LIT ) ;

(* -------------------------------------------------------------- Öznitelik -- *)

(* ---------------------------------------------------------- Fonksiyonlar -- *)

fn_item        = [ "pub" ] [ "unsafe" ] [ "async" ] [ "extern" STRING_LIT ]
                 "fn" IDENT [ generic_params ] "(" [ params ] ")"
                 [ "->" return_type ] [ effect_clause ] block ;

params         = param { "," param } [ "," ] ;
param          = self_param
               | [ "let" | "inout" | "sink" ] pattern ":" param_type ;
self_param     = [ "let" | "borrow" | "inout" | "sink" ] "self" ;
param_type     = [ "let" | "inout" ] type ;
return_type    = [ "let" | "inout" ] type ;

generic_params = "<" generic_param { "," generic_param } [ "," ] ">" ;
generic_param  = [ "const" ] IDENT [ ":" bounds ] ;
bounds         = bound { "+" bound } ;
bound          = IDENT ;

effect_clause  = "with" effect_name { "+" effect_name } ;
effect_name    = IDENT ;

(* ------------------------------------------------------------- Yapılar -- *)

struct_item    = [ "pub" ] "struct" IDENT [ generic_params ]
                 "{" nls [ struct_fields ] nls "}" ;
struct_fields  = struct_field { "," nls struct_field } [ "," ] ;
struct_field   = { attribute nls } [ "pub" ] IDENT ":" type [ "=" expr ] ;

(* --------------------------------------------------------------- Enumlar -- *)

enum_item      = [ "pub" ] "enum" IDENT [ generic_params ]
                 "{" nls [ variants ] nls "}" ;
variants       = variant { "," nls variant } [ "," ] ;
variant        = { attribute nls } IDENT [ variant_payload ] ;
variant_payload= "(" [ variant_fields ] ")" | "{" [ variant_fields ] "}" ;
variant_fields = variant_field { "," nls variant_field } [ "," ] ;
variant_field  = { attribute nls } [ "pub" ] ( IDENT ":" type | type ) ;

(* ------------------------------------------------------------ Arayüzler -- *)

interface_item = [ "pub" ] "interface" IDENT [ generic_params ]
                 [ ":" bounds ] "{" nls { interface_member nls } "}" ;
interface_member = { attribute nls } ( interface_fn | associated_type ) ;
interface_fn   = [ "async" ] "fn" IDENT [ generic_params ]
                 "(" [ params ] ")" [ "->" return_type ] [ effect_clause ]
                 [ block ] ;
associated_type= "type" IDENT [ ":" bounds ] ;          (* 0.3 *)

(* ------------------------------------------------------------ Uygulamalar -- *)

impl_item      = "impl" [ generic_params ] type [ "for" type ]
                 "{" nls { impl_member nls } "}" ;
impl_member    = { attribute nls } fn_item ;

(* ------------------------------------------------------- Sabit ve takma -- *)

const_item     = [ "pub" ] "const" IDENT ":" type "=" expr ;
type_item      = [ "pub" ] "type" IDENT [ generic_params ] "=" type ;

(* ------------------------------------------------- Modüller ve importlar -- *)

use_item       = [ "pub" ] "use" use_path [ "as" IDENT ] ;
use_path       = IDENT { "." IDENT } [ "." "*" ] ;
mod_item       = [ "pub" ] "mod" IDENT [ "{" nls { item nls } "}" ] ;

(* --------------------------------------------------------- C FFI bloğu -- *)

extern_block   = [ "pub" ] "extern" STRING_LIT "{" nls { extern_fn nls } "}" ;
extern_fn      = { attribute nls } "fn" IDENT "(" [ params ] ")"
                 [ "->" return_type ] [ effect_clause ] ;

(* --------------------------------------------------------- Test ve bench -- *)

test_item      = "test" STRING_LIT block ;
bench_item     = "bench" STRING_LIT block ;

(* ------------------------------------------------------- Aktör (0.3) -- *)

actor_item     = "actor" IDENT "{" nls { actor_member nls } "}" ;
actor_member   = { attribute nls } ( ( "let" | "var" ) IDENT ":" type [ "=" expr ]
                                     | fn_item ) ;

(* ------------------------------------------------------------- Deyimler -- *)

block          = "{" nls [ stmt { NL stmt } ] nls "}" ;

stmt           = { attribute nls } stmt_kind ;
stmt_kind      = let_stmt
               | expect_stmt
               | expr [ assign_op expr ] ;
let_stmt       = ( "let" | "var" ) pattern [ ":" type ] [ "=" expr ] ;
expect_stmt    = "expect" expr [ "," expr ] ;
assign_op      = "=" | "+=" | "-=" | "*=" | "/=" | "%="
               | "&=" | "|=" | "^=" | "<<=" | ">>=" ;

(* ----------------------------------------------------------- İfadeler -- *)

expr           = range_expr ;

range_expr     = or_expr [ range_op or_expr ] ;
range_op       = "..<" | "..=" ;

or_expr        = and_expr { "||" and_expr } ;
and_expr       = compare_expr { "&&" compare_expr } ;

compare_expr   = bitor_expr [ compare_op bitor_expr ] ;
compare_op     = "==" | "!=" | "<" | "<=" | ">" | ">=" ;

bitor_expr     = bitxor_expr { "|" bitxor_expr } ;
bitxor_expr    = bitand_expr { "^" bitand_expr } ;
bitand_expr    = shift_expr { "&" shift_expr } ;
shift_expr     = add_expr { shift_op add_expr } ;
shift_op       = "<<" | ">>" ;
add_expr       = mul_expr { add_op mul_expr } ;
add_op         = "+" | "-" ;
mul_expr       = unary_expr { mul_op unary_expr } ;
mul_op         = "*" | "/" | "%" ;

unary_expr     = unary_op unary_expr | postfix_expr ;
unary_op       = "!" | "-" | "+" | "~" | "*" | "&" [ "mut" ] | "await" ;

postfix_expr   = primary { postfix_op } ;
postfix_op     = "." IDENT [ generic_args ]
               | "::" IDENT [ generic_args ]
               | "::" generic_args                  (* turbofish: collect::<List<Int>>() *)
               | "." INT_LIT
               | "(" [ args ] ")" [ block ]
               | "[" [ expr_list ] "]"
               | "?" ;

primary        = literal
               | enum_shorthand
               | "(" [ expr { "," expr } [ "," ] ] ")"
               | "[" [ array_items ] "]"
               | block
               | if_expr
               | match_expr
               | while_expr
               | for_expr
               | loop_expr
               | labeled_expr
               | par_for_expr
               | closure_expr
               | unsafe_expr
               | region_expr
               | struct_lit
               | path_expr
               | "return" [ expr ]
               | "break" [ LABEL ] [ expr ]
               | "continue" [ LABEL ]
               | "self" ;

path_expr      = IDENT [ generic_args ] { "::" IDENT [ generic_args ] } ;
enum_shorthand = "." IDENT ;
struct_lit     = path_expr "{" nls [ struct_lit_fields ] nls "}" ;
struct_lit_fields = struct_lit_field { "," nls struct_lit_field } [ "," ] ;
struct_lit_field  = IDENT [ ":" expr ] | ".." expr ;

args           = arg { "," arg } [ "," ] ;
arg            = [ "let" | "inout" | "sink" ] [ IDENT ":" ] expr ;   (* mod onekli argüman: ECS sorgu parametreleri (taslak) *)
expr_list      = expr { "," expr } [ "," ] ;

array_items    = expr { "," expr } [ "," ] | expr ";" expr ;

(* ---------------------------------------------------- Denetim akışı -- *)

if_expr        = "if" condition block [ "else" ( if_expr | block ) ] ;
condition      = "let" pattern "=" expr | expr ;

match_expr     = "match" expr "{" nls [ match_arms ] nls "}" ;
match_arms     = match_arm { [ "," ] nls match_arm } [ "," ] ;
match_arm      = pattern [ "if" expr ] "=>" expr ;

while_expr     = "while" condition block ;
for_expr       = "for" pattern "in" expr block ;
loop_expr      = "loop" block ;                               (* taslak *)
labeled_expr   = LABEL ":" ( while_expr | for_expr | loop_expr ) ;  (* taslak: 'dis: for ... *)
par_for_expr   = "par" "for" par_bind { "," par_bind }
                 ( block | "reduce" expr assign_op expr ) ;   (* 0.3 *)
par_bind       = pattern "in" expr ;

unsafe_expr    = "unsafe" block ;
region_expr    = "region" IDENT block ;                       (* 0.2 *)

closure_expr   = "|" [ closure_params ] "|" expr
               | "||" expr ;
closure_params = closure_param { "," closure_param } [ "," ] ;
closure_param  = pattern [ ":" type ] ;

(* --------------------------------------------------------------- Desenler -- *)

pattern        = or_pattern ;
or_pattern     = single_pattern { "|" single_pattern } ;      (* taslak *)
single_pattern = "_"
               | literal
               | "-" INT_LIT
               | "(" [ pattern { "," pattern } [ "," ] ] ")"
               | "[" [ pattern_items ] "]"
               | path_expr [ "(" [ pattern { "," pattern } [ "," ] ] ")" ]
               | path_expr "{" nls [ field_patterns ] nls "}"
               | IDENT "@" single_pattern                     (* taslak *)
               | range_pattern ;                              (* taslak *)
pattern_items  = pattern { "," pattern } [ "," ]
               | ".." ;
field_patterns = field_pattern { "," nls field_pattern } [ "," ] ;
field_pattern  = IDENT [ ":" pattern ] | ".." ;
range_pattern  = literal ( "..<" | "..=" ) literal ;

(* ---------------------------------------------------------------- Türler -- *)

type           = fn_type | base_type ;
fn_type        = [ "extern" STRING_LIT ] "fn" "(" [ type { "," type } [ "," ] ] ")"
                 [ "->" type ] [ effect_clause ] ;
base_type      = "(" [ type { "," type } [ "," ] ] ")"
               | pointer_type
               | "any" bounds                                 (* 0.2 *)
               | "impl" bounds                                (* 0.3 *)
               | path_type ;
pointer_type   = "*" [ "mut" ] type ;
path_type      = IDENT [ generic_args ] { "." IDENT [ generic_args ] } ;

generic_args   = "<" generic_arg { "," generic_arg } [ "," ] ">" ;
generic_arg    = type | shape_arg | literal | "-" INT_LIT ;
shape_arg      = "[" shape_dim { "," shape_dim } [ "," ] "]" ;
shape_dim      = IDENT | INT_LIT | "?" ;

(* ------------------------------------------------------------ Değişmezler -- *)

literal        = INT_LIT | FLOAT_LIT | STRING_LIT | RAW_STRING_LIT | CHAR_LIT
               | "true" | "false" | "null" ;

(* ============================================================================
   SON
   ============================================================================ *)
```


### 3.3 Belirsizlik çözüm kuralları

EBNF, tüm ayrıştırma kararlarını tek başına belirlemez. Aşağıdaki 13 kural, ayrıştırıcının bu belirsizlikleri nasıl çözeceğini **zorunlu** olarak tanımlar (Taslak karar (T-11)). Bu kurallar 0.1'de conformance testleriyle doğrulanır.

1. **Koşuldan sonraki `{` bir bloktur.** `if`, `while`, `for` ve `match` başlıklarından sonra gelen `{` her zaman gövde bloğunu başlatır; struct değişmezi olarak yorumlanmaz. Koşulda struct değişmezi gerekiyorsa parantez zorunludur: `if (Nokta { x: 1.0, y: 2.0 }).x > 0.0 { ... }`.
2. **`match` guard'ındaki `if`.** `match` kolunda `if` gördüğünde bu bir `if let` değil, bir **guard**'dır; guard'ın koşulu `{` veya `=>` öncesinde biter.
3. **`if let`.** `if` sözcüğünden hemen sonra `let` geliyorsa bu bir `if let` ifadesidir; `let` bir değişken adı olsa bile (ör. `if let == 3`) `let` anahtar sözcüktür ve `if let` ayrıştırılır.
4. **`>>` bölünmesi.** Tür konumunda (`:` sonrası, `as` sonrası, tür argümanı içinde, `->` sonrası) `>>` iki ayrı `>` sayılır; böylece `List<List<Int>>` geçerlidir. İfade konumunda `>>` kaydırma işlecidir. Bir tür listesinin kapanışından hemen sonra gelen `>` ifade bağlamında kaydırma olarak kalır: `(a as List<Int>) >> 1`.
5. **İfade konumunda tür argümanları.** İfade içinde bir türe argüman vermek için türbofış biçimi zorunludur: `bos_liste::<Int>()`. `bos_liste<Int>()` bir karşılaştırma olarak ayrıştırılır ve hataya yol açar (T-60). Yol (`a::b`) ve `::` ile gelen ilişkili öğelerde (`List::<Int>::new()`) açı parantezleri doğrudan kullanılabilir.
6. **Tekli ve ikili işleçler.** `-`, `*`, `&`, `!`, `~` ifade **başında** (ya da başka bir işleçten, `(`, `,`, `=>`, `=`, `return` ve benzeri sınırlayıcılardan sonra) geldiğinde tekli; bir ifadeyi takip ettiğinde ikili işleçtir. `&` tekli konumda adres/ödünç alma, ikili konumda bit düzeyi ve işlemidir.
7. **Kapanış çubukları.** İfade başında `|` bir kapanış parametre listesi başlatır (`|x| ...`), `||` parametresiz kapanış başlatır (`|| ...`). Kapanış gövdesi, açılış `|` ile kapanış `|` arasındaki ifadenin sonuna kadar uzanır; gövde `|` işlecini içerebilir çünkü parametre listesinden sonra `|` bir kez kapanır: `|a| a | 1` geçerlidir (`a | 1` gövdedir).
8. **Desende `|`.** Desen bağlamında `|` "veya deseni" ayırır; kapsamı bir sonraki `=>`, `if`, `,`, `)` veya `}` belirtecine kadar sürer. `|` işleci desenlerde kullanılamaz.
9. **`..` ve `..=` aralıkları.** İfade bağlamında `a..<b` ve `a..=b` iki uçlu aralıklardır. `a..` (üst sınır yok) yalnızca indeksleme ve `for` başlığında geçerlidir (`a[1..]`, `for i in 1..`). Desen bağlamında `..` "kalan öğeler" jokeridir, aralık değildir.
10. **Etiket ve karakter değişmezi.** `'` ardından tek skaler değer ve `'` geliyorsa karakter değişmezidir; `'` ardından tanımlayıcı ve `:` geliyorsa etikettir. `'a'` karakterdir; `'a:` etikettir. Etiketler yalnızca döngü başında (`'ad: while ...`) ve `break 'ad` / `continue 'ad` konumunda geçerlidir.
11. **Kapanışlar ve takip eden bloklar.** Bir çağrının (`f(a, b)`) ardından aynı ifade içinde `{` gelirse bu bir **sondaki (trailing) kapanış** argümanıdır (6.8): `f(a) { |x| x }` = `f(a, |x| x)`. `if`, `while`, `for`, `match` ve `{` ile başlayan bloklar bu kuralın dışındadır: `if koşul { ... }` bir bloktur, kapanış argümanı değildir.
12. **`?` işleci.** `?` bir ifadeden sonra (postfix) geldiğinde hata yayma işlecidir. Tür biçiminde (`Tensor<Float32, [?]>`) köşeli parantez içindeyse dinamik boyuttur. İki konum birbirine karışmaz.
13. **`else` bağlantısı.** `else` her zaman en yakın eşleşmemiş `if`'e bağlanır. `if a { if b { x } else { y } }` içindeki `else` içteki `if`'e aittir.

### 3.4 Sürüm işaretleri

Dilbilgisi, 0.1'de etkin olmayan yapıları da içerir. Bunlar sürüm işaretleriyle ayrılır; 0.1 derleyicisi bu yapıları ayrıştırır ancak "bu sürümde desteklenmiyor" tanısıyla reddeder (16.5).

| Yapı | Sürüm | 0.1'de durum |
|---|---|---|
| `any Arayüz` türü (4.14) | 0.2 | Ayrıştırılır; `E01xx` "bu sürümde desteklenmiyor" |
| `region ad { ... }` ifadesi, `Arena<T>`, `Id<T>` (12.14) | 0.2 | Ayrıştırılır; reddedilir |
| `Tensor<...>` türü, tensör değişmezleri, `@gpu`, `grad`, `with grad` (4.15, 16.3) | 0.4 | Ayrıştırılır; reddedilir |
| `async fn`, `.await`, `with async`, `actor`, `par for`, `Task<T>` (16.2) | 0.3 | Ayrıştırılır; reddedilir |
| `Send`, `Sync` arayüzleri, `Mutex`, `Cell`, `Atomic` (12.18) | 0.3 | Ayrıştırılır; reddedilir |
| `loop` ve etiketli döngüler (8.4) | 0.1 (taslak) | Etkin (T-12); `loop`'un kalıcı olup olmayacağı S-01'de açıktır |
| `borrow self` alıcısı (6.5) | 0.1 (taslak) | Etkin; `self` ile eşdeğer (T-31, S-02) |
| İlişkili türler (`type Ad;` içinde, 4.19) | 0.3 | Ayrıştırılır; reddedilir |
| `type Ad = ...` tür takma adı | 0.1 | Etkin |

**Kural:** Rezerve anahtar sözcükler (2.4) 0.1'de tanımlayıcı olarak kullanılamaz. Sürüm işaretli bir yapıya benzeyen ama geçerli başka bir ayrıştırması olan kod, o ayrıştırmayla kabul edilir (ör. `any` bir değişken adı olarak kalır: `let any = 1` geçerlidir, çünkü `any` yalnızca tür konumunda anahtar sözcüktür).

---

<a id="bolum-4"></a>
## 4. Türler

### 4.1 Tür sistemine genel bakış

Cantle'ın tür sistemi **statik**, **nominal** ve **değer semantiğine dayalı**dır (plan §6). Her ifadenin derleme zamanında tek bir türü vardır; türler çalışma zamanında silinmez (generikler monomorfize edilir, plan §7.6). Aşağıdaki ilkeler tüm türler için geçerlidir:

- **Değer semantiği varsayılandır.** `let b = a` yazıldığında `b`, `a`'nın değerini alır; biri değiştiğinde diğeri etkilenmez. Büyük verilerde derleyici **kopyala-üzerine-yaz** (copy-on-write) ile kopyayı erteler (12.6).
- **`let` bağlaması değişmezdir.** Değerini değiştirmek için `var` gerekir (5.1).
- **Gizli kopya yoktur.** Büyük bir değerin kopyalanması ya açık bir `.clone()` çağrısıyla ya da değerin taşınmasıyla olur; taşıma `let`/`var` bağlamasında, `sink` parametresinde ve `return`'de gerçekleşir (12.5).
- **Boşluk `Option<T>`, hata `Result<T, E>` ile temsil edilir.** `null` yalnızca `unsafe` ham işaretçilerde vardır (2.5.8).
- **Türler üç ailedendir:** ilkel türler (4.2–4.6), bileşik türler (demet, dizi, koleksiyon, fonksiyon, aralık, tensör) ve kullanıcı tanımlı türler (`struct`, `enum`, `interface`, 9–10).

Türlerin yazımı:

| Tür | Yazım |
|---|---|
| Adlı tür | `Nokta`, `String`, `Int` |
| Generik tür | `List<Int>`, `Map<String, Nokta>`, `Result<(), FsError>` |
| Demet | `(Int, String)`, `()` |
| Dizi | `Array<Int, 3>` |
| Fonksiyon | `fn(Int, String) -> Bool` |
| Ödünç türü | `let Nokta`, `inout Nokta` (yalnızca parametre ve dönüş konumunda, 4.12) |
| Ham işaretçi | `*u8`, `*mut u8` (yalnızca `unsafe`, 12.16) |
| Dinamik arayüz (0.2) | `any Alan` |
| Tensör (0.4) | `Tensor<Float32, [B, T]>` |

### 4.2 İlkel türler

| Tür | Bit | Aralık / değer kümesi | Varsayılan |
|---|---|---|---|
| `Bool` | 8 | `true`, `false` | — |
| `Int` | 64 | −2⁶³ … 2⁶³−1 (i64) | Tamsayı değişmezlerinin varsayılanı |
| `Int8`, `Int16`, `Int32`, `Int64` | 8/16/32/64 | İkiye tümleyen işaretli | `Int64` = `Int` |
| `UInt8`, `UInt16`, `UInt32`, `UInt64` | 8/16/32/64 | 0 … 2ⁿ−1 | — |
| `Float` | 64 | IEEE-754 çift duyarlık (f64) | Ondalık değişmezlerinin varsayılanı |
| `Float32` | 32 | IEEE-754 tek duyarlık | — |
| `Char` | 32 | Bir Unicode skaler değeri (0 … 0x10FFFF, vekil aralık hariç) | — |
| `String` | — | UTF-8 metin (4.5) | — |

**Kısa takma adlar (Taslak karar (T-14)):** `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64` adları `Int8` … `UInt64` türlerinin **birebir takma adlarıdır**; plan örneklerinde `List<u8>`, `*u8` gibi kısa adlar kullanıldığı için 0.1'de tanımlıdır. `f32` ve `f64` yalnızca **değişmez son eki** olarak kullanılır; tür adı olarak `Float32` ve `Float` yazılır.

**Notlar:**

- `Char`, 32 bitlik bir Unicode skaler değeridir (Taslak karar (T-18)); `u32` ile aynı boyuttadır ama ayrı bir türdür, açık dönüşüm gerekir.
- `Bool`, 1 bitlik değil 1 baytlık bir türdür; `List<Bool>` bit sıkıştırması yapmaz (0.1).
- `Int` platformdan bağımsız olarak her zaman 64 bittir; `isize`/`usize` benzeri platforma bağlı tamsayı türü **yoktur** (Açık soru S-10'da boyut türü için `Nat` kullanımı görüşülür).

### 4.3 Sayısal davranış

**Aritmetik.** `+`, `-`, `*`, `/`, `%` işleçleri aynı türdeki iki sayı üzerinde çalışır ve sonuç aynı türdendir; farklı türler arasında örtük dönüşüm **yoktur** (`Int` + `Int32` hatadır; `x.to_int32()` gerekir).

**Tamsayı bölmesi.** Tamsayılarda `/` sıfıra doğru kırpar (`-7 / 2 == -3`), `%` bölünenin işaretini taşır (`-7 % 2 == -1`). Sıfıra bölme ve `MIN / -1` taşması çalışma zamanı hatasıdır (panik).

**Taşma (taslak karar (T-61)).** 0.1'de tamsayı taşması **denetimlidir**: hem hata ayıklama hem serbest bırakma derlemesinde taşma paniğe yol açar. Sarmalayan (wrapping) ve doygun (saturating) aritmetik açık yöntemlerle yapılır: `x.wrapping_add(y)`, `x.saturating_add(y)`, `x.checked_add(y) -> Option<Int>`, `x.overflowing_add(y) -> (Int, Bool)`. Serbest bırakma kipinde taşmanın sarmalamaya dönüşüp dönmeyeceği Açık soru S-10'dadır; dil 1.0'a kadar bu soruyu kapatmak zorundadır.

**Kayan nokta.** IEEE-754 anlamı geçerlidir: `NaN`, `+∞`, `-∞`, `-0.0` vardır. `NaN == NaN` **yanlıştır**; karşılaştırma için `x.is_nan()` kullanılır. Bu nedenle `Float` ve `Float32`, `Eq` ve `Ord` arayüzlerini **uygulamaz** (Taslak karar (T-15)); `Map<Float, T>` anahtarı olarak kullanılamaz. Kayan noktada `%` işleci kalanı hesaplar (`fmod` anlamı, T-16). Kayan nokta bölmesi sıfıra panik üretmez; IEEE sonucunu (`∞`/`NaN`) verir.

**Dönüşümler.**

| Dönüşüm | Yöntem | Kayıp davranışı |
|---|---|---|
| Genişleyen tamsayı (`Int8` → `Int`) | `x.to_int()` | Kayıpsız |
| Daraltan tamsayı (`Int` → `Int8`) | `x.to_int8()` | **Doygun** (Taslak karar (T-43)): aralık dışı değer sınıra çekilir |
| Tamsayı → kayan nokta | `x.to_float()` | 53 bitten büyük tamsayılarda yuvarlama |
| Kayan nokta → tamsayı | `x.to_int()` | Sıfıra kırpar; aralık dışıysa doygun |
| Bit deseni koruyarak | `x.to_bits()`, `Float::from_bits(u64)` | Bit düzeyinde aynen |
| Denetimli (`Option`) | `x.try_to_int8()` | Aralık dışıysa `None` (Taslak karar (T-17)) |

`as` anahtar sözcüğü 0.1'de **yoktur** (Açık soru S-09); tüm sayısal dönüşümler açık metotlarla yapılır. Bu, sessiz kayıpları engeller.

```cnt
fn ornek() -> Int {
    let a: Int = 300
    let kucuk = a.to_int8()          // doygun: 127
    let denetimli = a.try_to_int8()  // None
    let f = 3.9.to_int()             // 3 (sıfıra kırpar)
    let toplam = kucuk.to_int() + f
    toplam
}
```

### 4.4 `Bool` ve `Char`

- `Bool` iki değerlidir: `true`, `false`. `&&` ve `||` kısa devredir; `!` değil işlecidir. `if`/`while` koşulu **yalnızca `Bool`** olabilir; tamsayı doğruluk değeri olarak kullanılamaz (`if 1 { }` hatadır).
- `Char` tek bir Unicode skaler değeridir. Karşılaştırma kod noktasına göre yapılır; `Char`, `Eq` ve `Ord` uygular.
- `Char` üzerinde: `is_alphabetic()`, `is_numeric()`, `is_whitespace()`, `is_uppercase()`, `is_lowercase()`, `to_uppercase() -> Char`, `to_lowercase() -> Char`, `to_int() -> Int` (kod noktası), `Char::from_int(n: Int) -> Option<Char>`.
- `Char` ile `String` arasında örtük dönüşüm yoktur: `let s = 'a'.to_string()` açık çağrı gerektirir (veya `"{c}"` enterpolasyonu).

### 4.5 `String`, `StringView` ve `StringBuilder`

**`String`** — sahipli, büyüyebilir, UTF-8 kodlu metin. Plan §7.3'teki üç metin türünden biridir.

- Her zaman geçerli UTF-8 içerir. Bayt erişimi `s.bytes()` yineleyicisiyle yapılır; `s[i]` **indeksleme yoktur** (Taslak karar (T-19)), çünkü bir UTF-8 karakteri 1–4 bayt tutabilir ve indeksleme O(1) değildir. Karakter erişimi `s.chars()` yineleyicisiyle, dilim erişimi `s.slice(bas: Int, son: Int) -> StringView` ile (bayt konumları; sınırlar karakter sınırı olmak zorundadır) yapılır.
- `+` işleci `String` için **tanımlı değildir** (Taslak karar (T-41)); birleştirme `.append(...)` (inout) veya `StringBuilder` ile yapılır. `s1 + s2` yazmak derleme hatasıdır.
- Sık kullanılan yöntemler: `len() -> Int` (bayt), `char_count() -> Int`, `is_empty() -> Bool`, `contains(desen: StringView) -> Bool`, `starts_with`, `ends_with`, `find`, `split(ayirici: Char) -> List<String>`, `trim() -> StringView`, `to_uppercase() -> String`, `to_lowercase() -> String`, `parse_int() -> Option<Int>`, `repeat(n: Int) -> String`, `clone() -> String`.
- Metin değişmezleri `String` türündendir (`"abc"`); derleyici değişmezleri statik veriye yerleştirir ve kopyalamayı öteleyebilir (12.6).

**`StringView`** — bir `String`'in (veya ham UTF-8 belleğinin) ödünç alınmış, değişmez görünümü. `let StringView` parametre türü olarak kullanılır; sahibi değildir, kopyalamak ucuzdur (işaretçi + uzunluk).

- `String`'den `StringView`'e örtük geçiş vardır: `StringView` bekleyen bir parametreye `String` verilebilir (derleyici ödünç alır). Tersi yoktur.
- `StringView` yaşam süresi derleyici tarafından çıkarılır; kendisini ödünç veren `String`'den uzun yaşayamaz (12.11).
- `StringView` `.to_string()` ile sahipli `String`'e kopyalanır.

**`StringBuilder`** — parça parça metin oluşturmak için sahipli tampon. `StringBuilder::new()`, `b.push(parca: StringView)` (inout), `b.push_char(c: Char)`, `b.push_fmt(...)`? 0.1'de biçimlendirme enterpolasyonla yapılır: `b.push("{ad}: {yas}")`; `b.build() -> String` (sink) son metni döndürür. Plan §7.3 bu üç türü "üç metin türü" olarak sayar (Açık soru S-31'de yaşam süresi ayrıntıları açıktır).

```cnt
use std.io.print

fn birlestir(parcalar: List<String>) -> String {
    var b = StringBuilder::new()
    for (i, p) in parcalar.iter().enumerate() {
        if i > 0 { b.push(", ") }
        b.push(p)
    }
    b.build()
}

fn main() {
    let s = birlestir(["elma", "armut", "kiraz"])
    print("{s} — {s.len()} bayt")
}
```

### 4.6 Birim türü ve `Never`

- **Birim türü `()`**: değeri tek bir şeydir, `()`. Değer döndürmeyen fonksiyonların dönüş türüdür (dönüş türü yazılmazsa varsayılan `()`'tir, T-24). Boş demet olarak da yazılır; `Result<(), Hata>` gibi türlerde başarı değeri olarak kullanılır.
- **`Never`**: değeri olmayan tür. Hiçbir zaman normal yolla dönmeyen ifadelerin türüdür: `return`, `break`, `continue`, `panic(...)`, `todo()`, `unreachable()`. `Never`, her türe dönüşür (boş tür, bottom type): `if x > 0 { x } else { panic("negatif") }` ifadesi `Int` türündedir. `Never` bir değişkenin türü olamaz ve fonksiyon dönüş türü olarak yazılamaz (0.1 taslağı; `-> Never` yazmak `E02xx` üretir).

### 4.7 Demetler

Demet, sıralı, sabit boyutlu, farklı türlerden öğeler içeren bileşik değerdir: `(Int, String, Bool)`. Boş demet `()` birim türüdür. Tek öğeli demet **yoktur** (`(Int)` parantezli `Int`'tir).

- Öğe erişimi `d.0`, `d.1` ... ile yapılır. Demet indeksi bir tamsayı değişmezi olmak zorundadır.
- Demetler 2 ile 12 arasında öğe içerebilir (Taslak karar (T-20)); daha fazla öğe için yapı (`struct`) kullanılır.
- Demetler kopyalanabilir, taşınabilir, karşılaştırılabilir (öğeleri `Eq`/`Ord` uyguluyorsa demet de uygular) ve desenle parçalanabilir: `let (x, y) = nokta`.
- Demet türleri yapısal olarak eşittir: `(Int, String)` her yerde aynı türdür.

```cnt
fn bolum(a: Int, b: Int) -> (Int, Int) {
    (a / b, a % b)
}

fn ornek() -> Int {
    let (bolum, kalan) = bolum(17, 5)
    let d = (1, "iki", true)
    if d.2 { bolum + kalan } else { 0 }
}
```

### 4.8 `Array<T, N>` — sabit boyutlu dizi

`Array<T, N>`, `N` öğeli, sabit boyutlu, bitişik bellekte türdeş bir dizidir. `N` bir **const generik** parametredir (`Nat`, negatif olmayan tamsayı sabiti) ve derleme zamanında bilinir.

- Yazım: `Array<Int, 3>`, `Array<u8, 16>`. Boyut, türün bir parçasıdır: `Array<Int, 3>` ile `Array<Int, 4>` farklı türlerdir.
- Değişmez: `[1, 2, 3]` (beklenen tür `Array<Int, 3>` ise). `[0; 64]` tekrar biçimi **0.1 taslağında yoktur** (Açık soru S-30); 64 öğeli sıfır dizisi için `Array::filled(0)` kullanılır (const bağlamda ise `[0, 0, 0, ...]` açıkça yazılır veya `const SIFIRLAR: Array<u8, 64> = [0, 0, ...]`).
- `len() -> Int` derleme zamanı sabitidir. `a[i]` sınır denetimlidir; sınır dışı erişim paniktir (derleyici sabit indeksleri denetler).
- Değer semantiğidir: `let b = a` diziyi kopyalar (derleyici kopyayı öteleyebilir, 12.6); `var` dizi öğeleri değiştirilebilir (`a[0] = 1`).
- Yığın üzerinde yer alır (12.2); çok büyük diziler `Box<Array<...>>` veya `List<T>` ile yığına taşınır.
- `Array<T, N>`, `N` bilindiğinde `Iterable<T>` uygular; `for x in dizi` ile yinelenir.

```cnt
fn toplam(d: Array<Int, 4>) -> Int {
    var t = 0
    for x in d { t += x }
    t
}

fn ornek() -> Int {
    var d: Array<Int, 4> = [1, 2, 3, 4]
    d[0] = 10
    toplam(d)
}
```

### 4.9 Koleksiyonlar: `List<T>`, `Map<K, V>`, `Set<T>`

Koleksiyonlar yığın üzerinde yaşayan, büyüyebilir, sahipli türlerdir (`std.collections`). Hepsi **değer semantiği** taşır: kopyalama kopyala-üzerine-yaz ile ötelenir; paylaşılan değiştirilebilir koleksiyon için `Shared<...>` gerekir (12.12).

| Tür | Anlamı | Örnek |
|---|---|---|
| `List<T>` | Sıralı, indekslenebilir, dinamik dizi | `List<Int>`, `List<String>` |
| `Map<K, V>` | `Eq + Hash` anahtarlı sözlük | `Map<String, Int>` |
| `Set<T>` | `Eq + Hash` öğelerden küme | `Set<Int>` |

**Ortak kurallar:**

- Değişmez yazımı `[a, b, c]` ve `{k: v, ...}` biçimindedir; boş koleksiyon `List::new()`, `Map::new()`, `Set::new()` ile (veya beklenen türden çıkarımla `[]`, `{}`) oluşturulur (T-13: dizi değişmezinin türü beklenen türe göre `Array` veya `List` olur).
- `Map` anahtarı `Eq` + `Hash` uygulamalıdır; `Float` anahtar olamaz (T-15).
- Yinelenme `for x in k` ile (sahiplik/ödünç kuralı için 12.10) yapılır; indeks gerekiyorsa `k.iter().enumerate()` kullanılır (T-47: `inout` yineleyici öğeleri değiştirilebilir bağlar).
- Standart yöntem imzaları Açık soru S-42'dedir; 0.1 taslağındaki ortak adlar aşağıdadır.

**`List<T>`:** `push(sink deger: T)` (öğeyi taşır; sonradan kullanılamaz, S-38), `pop() -> Option<T>`, `insert(i: Int, sink deger: T)`, `remove(i: Int) -> T`, `get(i: Int) -> Option<T>`, `first() -> Option<T>`, `last() -> Option<T>`, `len() -> Int`, `is_empty() -> Bool`, `clear()`, `contains(x: let T) -> Bool`, `iter()`, `iter_mut()`, `sort()` (`T: Ord`), `sort_by(karsilastir: fn(let T, let T) -> Int)`, `reverse()`, `slice(bas: Int, son: Int) -> List<T>` (kopya), `reserve(n: Int)`, `capacity() -> Int`, `extend(...)`, `filter(...)`, `map(...)` (yineleyicilerde, 4.9.1).

**`Map<K, V>`:** `insert(sink k: K, sink v: V) -> Option<V>`, `get(k: let K) -> Option<V>`, `get_mut(k: let K) -> Option<inout V>`, `remove(k: let K) -> Option<V>`, `contains_key(k: let K) -> Bool`, `len() -> Int`, `is_empty() -> Bool`, `keys()`, `values()`, `entries()` (yineleyiciler), `clear()`.

**`Set<T>`:** `insert(sink x: T) -> Bool`, `contains(x: let T) -> Bool`, `remove(x: let T) -> Bool`, `len() -> Int`, `union`, `intersection`, `difference`, `iter()`.

#### 4.9.1 Yineleyiciler (`Iterable<T>`, `Iterator<T>`)

0.1'de yineleyici protokolü **somut** bir arayüzdür (Taslak karar (T-25); ilişkili türler 0.3'e kadar yoktur, 4.19):

```cnt
interface Iterator<T> {
    fn next(inout self) -> Option<T>
}

interface Iterable<T> {
    fn iter(self) -> Iterator<T>
}
```

- `for x in deger` ifadesi, `deger` `Iterable<T>` uyguluyorsa `deger.iter()` çağırır ve `next()` `None` dönene kadar yineler.
- Uyarlayıcılar `Iterator<T>` üzerinde metotlardır: `map(f: fn(T) -> U) -> Iterator<U>`, `filter(f: fn(let T) -> Bool) -> Iterator<T>`, `take(n: Int)`, `skip(n: Int)`, `enumerate() -> Iterator<(Int, T)>`, `zip(...)`, `chain(...)`, `rev()` (iki yönlü yineleyicide), `collect<C: FromIterator<T>>() -> C` (`collect::<List<Int>>()`).
- Tüketen metotlar: `count() -> Int`, `sum() -> T` (`T: Add`), `fold<A>(baslangic: A, f: fn(A, T) -> A) -> A`, `for_each(f: fn(T))`, `any(f: fn(T) -> Bool) -> Bool`, `all(...) -> Bool`, `find(f) -> Option<T>`, `position(f) -> Option<Int>`, `min()`, `max()`, `to_list() -> List<T>`.
- `iter_mut()` / `inout` yineleyici: öğeleri değiştirilebilir bağlar olarak verir (T-47): `for x in list.iter_mut() { x.alan = 0 }` (burada `x` bir `inout` bağdır; atama öğenin kendisini değiştirir).
- Tembeldir: `map`/`filter` hemen hesaplamaz; `collect`, `for` veya tüketen bir metot çalıştırır. 0.1'de yineleyicileri aynı anda tüketen zincirlerde ödünç kuralları geçerlidir (12.10).

```cnt
use std.io.print

fn ornek(liste: List<Int>) -> Int {
    let ciftler = liste.iter().filter(|x| x % 2 == 0).map(|x| x * x).collect::<List<Int>>()
    let t = ciftler.iter().fold(0, |a, x| a + x)
    print("Kare toplamı: {t}")
    t
}
```

### 4.10 `Option<T>` ve `Result<T, E>`

Dilin boşluk ve hata türleridir; `enum` olarak standart kütüphanede tanımlanır (plan §7.4). İkisi de `@derive(Eq, Clone, Show)` alır (`T`/`E` uygun arayüzleri uyguluyorsa).

```cnt
enum Option<T> {
    Some(T),
    None,
}

enum Result<T, E> {
    Ok(T),
    Err(E),
}
```

**`Option<T>` yöntemleri:** `is_some()`, `is_none()`, `unwrap() -> T` (panik), `unwrap_or(alternatif: T) -> T`, `unwrap_or_default() -> T` (`T: Default`), `map<U>(f: fn(T) -> U) -> Option<U>`, `and_then<U>(f: fn(T) -> Option<U>) -> Option<U>`, `or(alternatif: Option<T>) -> Option<T>`, `filter(f: fn(let T) -> Bool) -> Option<T>`, `ok_or<E>(hata: E) -> Result<T, E>`, `as_ref() -> Option<let T>`.

**`Result<T, E>` yöntemleri:** `is_ok()`, `is_err()`, `unwrap() -> T` (panik), `unwrap_or(alternatif: T) -> T`, `unwrap_err() -> E`, `map<U>(f: fn(T) -> U) -> Result<U, E>`, `map_err<F>(f: fn(E) -> F) -> Result<T, F>`, `and_then<U>(f: fn(T) -> Result<U, E>) -> Result<U, E>`, `ok() -> Option<T>`, `err() -> Option<E>`, `context(mesaj: StringView) -> Result<T, Hata>` (11.5).

**Neden `expect` metodu yok?** `expect` bir anahtar sözcüktür (`expect kosul`, test gövdesinde, 8.5 ve 14.6); bu yüzden `Option`/`Result` üzerinde `expect(...)` adlı bir metot **tanımlı değildir** (Taslak karar; S-42). Mesajlı panik için `match` ya da `if let` ile `panic("...")` çağrılır; mesajsız panik için `unwrap()` vardır (11.2).

- `Option` ve `Result` **değer türüdür**; içlerindeki değer satır içinde (inline) tutulur, ek yığın ayırması yapılmaz.
- `?` işleci yalnızca `Option` veya `Result` döndüren fonksiyonlarda kullanılır (7.8, 11.3).
- `Option<T>` `T`'nin `Eq`/`Ord`/`Hash` uygulamasını kendiliğinden devralır; `None`, `Some(x)`'ten küçüktür (türetilmiş sıralama: önce varyant sırası).
- `?`, `Err(e)` değerini kapsayan fonksiyonun hata türüne `From` arayüzüyle dönüştürür (plan §15.2: "`?` dönüşümleri (`From`)"): kapsayan fonksiyon `Result<U, E2>` döndürüyorsa `E2: From<E1>` uygulamalıdır. `From` uygulanmıyorsa derleme hatasıdır; açık dönüşüm `.map_err(...)` ile yapılır (S-29).

### 4.11 Fonksiyon türleri

Fonksiyon türü `fn(Parametreler) -> Dönüş` biçimindedir: `fn(Int, String) -> Bool`, parametresiz `fn() -> ()` (kısaca `fn()`).

- Fonksiyon türü, **adlandırılmış fonksiyonlardan** (fonksiyon öğesi, statik metot) ve **yakalamayan kapanışlardan** oluşur. Yakalayan kapanışlar kendi anonim türlerine sahiptir (6.7) ve `fn(...)` beklemez; kapanış yakalamıyorsa `fn(...)` türüne dönüşür.
- Parametre modları fonksiyon türünde yazılmaz: `fn(inout Nokta)` değil, `fn(Nokta) -> ()`. Ödünç ve `inout` bilgisi çağrı yerinde belirlenir; fonksiyon türü bir değer türüdür ve kopyalanabilir (işaretçi boyutunda).
- `fn(...)` türü `Send` ve `Sync` uygular (12.18, 0.3).
- Yabancı C fonksiyonları `extern "c" fn(...)` türündedir ve yalnızca `unsafe` içinde çağrılır (15.4).

```cnt
fn uygula(f: fn(Int) -> Int, x: Int) -> Int {
    f(x)
}

fn kare(x: Int) -> Int { x * x }

fn ornek() -> Int {
    uygula(kare, 5)            // 25
    uygula(|x| x + 1, 5)       // 6 — yakalamasız kapanış fn(Int) -> Int'e dönüşür
}
```

### 4.12 Sahiplik türleri: `let T`, `inout T`, `sink T`

Bir değerin bir fonksiyona **nasıl verildiği** parametre türünde belirtilir (plan §6.2). Bu üç biçim yalnızca parametre ve dönüş türü konumunda geçerlidir; değişken türü olarak yazılamaz (5.1'deki `let`/`var` bağlama sözcükleriyle karıştırılmamalıdır).

| Mod | Yazım | Anlamı | Çağrıda |
|---|---|---|---|
| Ödünç (salt-okunur) | `x: let T` (kısa: `x: T`) | Çağıran sahiptir; fonksiyon okur, saklayamaz | `f(&a)` veya `f(a)` — ikisi de geçerli; derleyici gerekirse ödünç alır |
| Ödünç (değiştirilebilir) | `x: inout T` | Fonksiyon değeri yerinde değiştirebilir | `f(&a)`; `a` `var` olmak zorundadır |
| Sahiplik | `x: sink T` | Fonksiyon sahipliği devralır; çağıranda değer tükenir | `f(a)`; sonradan `a` kullanılamaz |

- Parametre türünde `T` yazmak `let T` ile aynıdır; varsayılan mod **ödünçtür**.
- `sink` parametresi bir değeri **taşır**: çağıran değeri bir daha kullanamaz. `sink` içinde değer yerel bir `var` gibi davranır; `sink` değeri döndürmek için `return` ile geri verilebilir (plan §6.2'deki `tuket` örneği).
- Bir `inout` parametresi başka bir değişkene bağlanamaz ve saklanamaz; yalnızca çağrı süresince geçerlidir (Açık soru S-37: `inout` parametresinin kapsamı ve kaçamayacağı).
- Dönüş türünde `let T` yazmak, bir **ödünç döndürmek** anlamına gelir; döndürülen ödünç, ödünç veren bir parametreye bağlanmak zorundadır (12.11, Açık soru S-05). `sink T` dönüş türü sahiplik devri anlamına gelir ve `T` yazmakla aynıdır.

```cnt
fn uzunluk(liste: let List<Int>) -> Int { liste.len() }     // okur, kopyalamaz
fn ekle(inout liste: List<Int>, x: Int) { liste.push(x) } // yerinde değiştirir
fn tuket(sink liste: List<Int>) -> List<Int> { liste }    // sahipliği alır ve geri verir

fn ornek() -> Int {
    var l: List<Int> = [1, 2]
    ekle(&l, 3)
    let l2 = tuket(l)   // l artık kullanılamaz
    uzunluk(l2) + l2.len()
}
```

### 4.13 Aralıklar

Aralık ifadeleri `..<` (bitiş hariç) ve `..=` (bitiş dâhil) ile yazılır: `0..<n`, `0..=255`, `'a'..='z'`.

- Aralık türü, `T: Ord` olmak üzere `Range<T>` (hariç) ve `RangeInclusive<T>` (dâhil) adlarındadır (adlar taslaktır; tek bir tür de olabilir). Aralıklar `Iterable<T>` uygular: `for i in 0..<n { ... }`.
- `a..<b` boş olabilir (`b <= a`); bu durumda yineleyici hiç öğe üretmez.
- Aralıklar `List` dilimlemede (`l[1..<3]` → `List<T>` kopyası) ve `match` desenlerinde (0.1'de yalnızca tamsayı/karakter aralık desenleri taslak; S-15) kullanılır.
- Açık uçlu `a..` biçimi yalnızca indeksleme (`l[2..]`) ve `for` başlığında (`for i in 1..`) geçerlidir.

### 4.14 `any` — dinamik arayüz türü (0.2)

`any Arayüz` türü, arayüzü uygulayan herhangi bir değeri tür silinmesiyle (type erasure) tutar; çağrılar sanal tablo (vtable) üzerinden yapılır. **0.2 sürümüne aittir**; 0.1'de yazılırsa `E01xx` "bu sürümde desteklenmiyor" tanısı verilir (3.4).

- `let x: any Alan = daire` — `Daire`, `Alan` uyguluyorsa geçerlidir.
- `any Alan`, `Send` değildir; iş parçacıkları arasında paylaşmak için 0.3'te `any Alan + Send` gibi sınırlar gerekecektir (Açık soru S-24).
- 0.1'de dinamik dağıtım yerine **generikler** (monomorfize, 10.6) ve `enum` ile kapalı kümeler kullanılır (plan §7.6).

### 4.15 Tensör türleri (0.4)

`Tensor<Eleman, [Boyutlar...]>` — sayısal hesaplama ve `grad` (0.4) için çok boyutlu, bitişik dizilerdir. **0.4 sürümüne aittir.**

- `Tensor<Float32, [B, T]>` — iki boyutlu; `Tensor<Float32, [?]>` — dinamik boyut (şekil çalışma zamanında).
- `@gpu` özniteliği ve `with grad` efektleriyle birlikte kullanılır (16.3); şekil uyuşmazlığı derleme zamanında `E0501` ile yakalanır (17.3).
- 0.1'de bu türler ayrıştırılır ancak reddedilir; 0.1 kullanıcısı sayısal işler için `Array`/`List` kullanır.

### 4.16 Tür takma adları ve `Self`

**Takma ad:** `type Mesafe = Float`, `type Sonuc<T> = Result<T, Hata>`. Takma ad yeni bir tür **oluşturmaz**; yalnızca başka bir ad verir. Takma adın kapsamı modülüdür ve `pub type` ile dışa açılabilir (Açık soru S-13: takma adın arayüzlerde eşdeğer sayılıp sayılmayacağı).

**`Self`:** Bir `impl` veya `interface` bloğu içinde o türün kendisini belirtir. `impl Nokta { fn sifir() -> Self { Nokta { x: 0.0, y: 0.0 } } }` (Taslak karar (T-23)). `Self` bir arayüz içinde arayüzü uygulayan türü belirtir: `interface Karsilastir { fn karsilastir(self, diger: Self) -> Int }`.

### 4.17 Tür çıkarımı

Türler her yerde yazılmak zorunda değildir; derleyici aşağıdaki yerlerde türü çıkarır (plan §7.2, §13.1):

| Yer | Çıkarım kaynağı |
|---|---|
| `let x = ifade` | `ifade`'nin türü |
| Kapanış parametreleri | Beklenen fonksiyon türü; yoksa çağrı/bağlam |
| Generik fonksiyon çağrısı | Argüman türlerinden (ve dönüş beklentisinden) |
| `?` sonrası ifade | Kapsayan fonksiyonun dönüş türü |
| Değişmezler | Bağlam; yoksa varsayılanlar (`Int`, `Float`) |
| `Vec`/`List` değişmezleri | Beklenen tür (T-13); yoksa `List<T>` |
| Döngü değişkeni | `Iterable<T>`'nin `T`'si |
| Dönüş türü (bloklu `fn`) | **Çıkarılmaz** (T-24): yazılmazsa `()`'tir. Açık soru S-06. |

Kurallar:

- Çıkarım **yereldir ve akışa duyarlıdır**; derleyici tüm fonksiyon gövdesini görür, ama fonksiyonun dönüş türünü çağıranlardan çıkaramaz (karşılıklı özyinelemeli fonksiyonlarda dönüş türü yazılmak zorundadır).
- Bir tür belirsiz kalırsa hata (`E02xx`) verilir; `let x = List::new()` yazılamaz, `let x: List<Int> = List::new()` gerekir.
- Tür ek açıklaması her zaman çıkarımı **yener**; uyuşmazlık hatadır.

### 4.18 Değer türleri ve standart arayüzler

Her tür (ilkel türler dâhil) aşağıdaki arayüzleri uygulayabilir. Bunlar `std.core` içinde tanımlıdır; `@derive(...)` (9.7) ile otomatik türetilebilirler.

| Arayüz | Anlamı | Türetilebilir |
|---|---|---|
| `Eq` | `fn eq(self, diger: Self) -> Bool` — eşdeğerlik bağıntısı | Evet |
| `Ord` | `fn cmp(self, diger: Self) -> Int` (`-1`, `0`, `1`); `Eq` gerektirir | Evet |
| `Hash` | `fn hash(self) -> UInt64`; `Eq` gerektirir | Evet |
| `Clone` | `fn clone(self) -> Self` — açık derin kopya | Evet |
| `Default` | `fn default() -> Self` — varsayılan değer | Evet |
| `Show` | `fn show(self) -> String` — insan-okur biçim (`{}`) | Evet |
| `Format` | `fn format(self, belirtec: StringView) -> String` — biçim belirteçli (`{:>8.2}`) | Hayır (elle) |
| `From` | `fn from(deger: T) -> Self` — dönüşüm (`?` ile hata dönüşümü dâhil, 11.3) | Hayır (elle) |
| `Error` | `fn message(self) -> String` — hata mesajı (11.6) | Hayır (elle) |
| `Num` | `+`, `-`, `*`, `/` işlemleri (ilkel sayılar) | Hayır |
| `Drop` | `fn drop(inout self)` — yıkıcı (12.15) | Hayır (elle) |
| `Send`, `Sync` | 0.3 işaret arayüzleri (12.18) | Otomatik |
| `Drop` | `fn drop(inout self)` — yıkıcı (12.15) | Hayır (elle) |

- `Eq` ve `Ord` **tutarlı** olmak zorundadır: `a == b` ise `a.cmp(b) == 0` olmalıdır (önerilir; derleyici denetlemez).
- `Float`/`Float32` `Eq` ve `Ord` uygulamaz (T-15). `Map`/`Set` anahtarları `Eq + Hash` gerektirir.
- `Show` uygulayan her tür enterpolasyonda `{}` ile yazılabilir; biçim belirteci (`{:>8.2}`) verildiğinde `Format` gerekir (7.11). `Show` uygulamayan bir tür `{}` ile yazılmak istenirse derleme hatasıdır (`E02xx`); başka bir biçime geri düşüş (fallback) yoktur.
- `Clone` **açık** kopyadır: `let b = a.clone()` çağrılmadan kopya oluşmaz (kopyala-üzerine-yaz ötelenmesi dışında, 12.6).
- `Copy` arayüzü **yoktur**: küçük değerler (sayılar, `Bool`, `Char`, demetler) derleyici tarafından önemsiz biçimde kopyalanır; kullanıcı türleri için kopya her zaman açıktır.

### 4.19 İlişkili türler (0.3)

0.3'te arayüzler ilişkili tür bildirebilir: `interface Iterator { type Item; fn next(inout self) -> Option<Item> }` (plan §7.6). 0.1'de ilişkili türler **yoktur** (T-25); yineleyici protokolü `Iterator<T>` olarak tür parametresiyle yazılır (4.9.1). 0.1 derleyicisi `interface` içinde `type Ad;` görürse `E01xx` verir.

İlişkili türlerle birlikte `where` cümleleri (Açık soru S-13) ve tür çıkarımı genişleyecektir; bu, 0.3'ün başlıca dil değişikliklerindendir.

---

<a id="bolum-5"></a>
## 5. Değişkenler, Değişmezlik, Gölgeleme, Kapsam ve Yıkım Sırası

### 5.1 `let` ve `var`

Cantle'de değişkenler iki sözcükle bağlanır (plan §5.1):

- **`let`** — değişmez (sabit) bağlama. Bağlandıktan sonra değeri değiştirilemez, `inout` olarak verilemez. Dilin **varsayılanı** budur; değişmeyecek her değer `let` ile bağlanmak zorundadır.
- **`var`** — değiştirilebilir bağlama. Değeri yeniden atanabilir, alanları/öğeleri değiştirilebilir, `inout` olarak verilebilir.

```cnt
let pi = 3.14159        // değişmez
var sayac = 0           // değiştirilebilir
sayac += 1              // geçerli
// pi = 3.0             // HATA: değişmez bağlamaya atama (E03xx)
```

Kurallar:

- `let` bağlaması değişmezdir, ancak bağladığı değerin **derinlemesine** değişmez olduğunu iddia etmez: `let liste: List<Int>` bağlaması `inout` verilemez ve `liste.push(...)` çağrılamaz, ama `liste`'nin bir kopyası `var` ise değiştirilebilir. (Değer semantiği gereği `let liste`'nin içeriği paylaşılmaz; başka bir `var` bağlama onu etkileyemez.)
- `let`/`var` bir **bağlamadır**, atama değil: aynı adla ikinci kez yazmak yeni bir bağlama (gölgeleme) oluşturur (5.4), eski bağlamayı değiştirmez.
- `var` bağlamasına ilk değer atanmadan okunamaz (5.3).
- `let`/`var` bir **deyimdir** (blok içinde satırla ayrılır), ifade değildir; değeri yoktur.

### 5.2 Tür ek açıklaması

Biçim: `let ad: Tür = ifade`, `var ad: Tür = ifade`. Tür ek açıklaması isteğe bağlıdır; yazıldığında ifadenin türüyle **tam olarak** uyuşmak zorundadır (örtük dönüşüm yoktur).

```cnt
let n: Int = 42
let kesir: Float = 1.5
let bos: List<Int> = []
let nokta: Nokta = Nokta { x: 1.0, y: 2.0 }
```

Tür ek açıklaması şu durumlarda **zorunludur**: (a) ifadenin türü bağlamdan çıkarılamıyorsa (`let l: List<Int> = List::new()`), (b) değişmezin türü varsayılandan farklı olacaksa (`let x: Int8 = 5`), (c) genel API'de okunabilirlik için önerilir.

### 5.3 İlk değer zorunluluğu

Her `let`/`var` bağlaması **tanımlandığı yerde** bir ilk değer almak zorundadır (Taslak karar (T-26)):

```cnt
let a = 1          // geçerli
// var b: Int      // HATA: ilk değer yok (E03xx)
// b = 2
```

"Önce tanımla, sonra ata" kalıbı 0.1'de **yoktur** (Açık soru S-07). Koşullu başlatma gerektiğinde `if` bir **ifade** olduğu için değeri doğrudan bağlanır:

```cnt
let sinir = if ayarlar.buyuk { 100 } else { 10 }
```

Bir döngü içinde biriktirilecek değer, başlangıç değeriyle bağlanır: `var toplam = 0`.

### 5.4 Gölgeleme (shadowing)

Aynı kapsamda ya da iç kapsamda aynı adla yeni bir `let`/`var` yazmak önceki bağlamayı **gölgeler**. Gölgeleme, türü değiştirmek (ör. `Int` → `String`) veya bir değeri dönüştürmek için kullanılır ve **önerilir**:

```cnt
fn ornek(girdi: String) -> Int {
    let girdi = girdi.trim()          // yeni bağlama: StringView (trim görünüm döndürür)
    let uzunluk = girdi.len()          // StringView.len() -> Int
    let uzunluk = uzunluk.to_float()   // tür değişti: Float
    uzunluk.to_int()
}
```

- Gölgelenen bağlama, yeni bağlama oluşturulduğu anda **yıkılır** (sahip olduğu kaynak serbest bırakılır, T-28), çünkü yeni bağlama aynı adı işgal eder ve eski değere erişilemez.
- Gölgeleme bir `let` bağlamasını `var` yapabilir ve tersini de yapabilir; değişmezlik gölgeleme yoluyla değiştirilemez: `let x = 1; var x = 2` yeni bir değişken yaratır, eski `x`'i değiştirmez.
- Döngü gövdesinde her yineleme yeni bir kapsamdır; döngü içindeki `let` bağlaması yineleme sonunda yıkılır.
- Gölgeleme, aynı kapsamda aynı adla **ikinci bir `fn`/`struct`** tanımlamak için geçerli değildir (öğeler gölgelenmez; yinelenen tanım hatadır).

### 5.5 Kapsam ve yaşam süresi

- Bir bağlamanın kapsamı, tanımlandığı **bloğun sonuna** (dâhil) kadardır. Blok, `{ ... }` ile yazılan gövdedir (fonksiyon gövdesi, `if`/`else` dalı, döngü gövdesi, `unsafe` bloğu, `region` bloğu, çıplak blok).
- Blok sona erdiğinde kapsam içindeki bağlamalar **ters sırayla** yıkılır (son bağlanan ilk yıkılır; alanlar bildirim sırasıyla yıkılır — Açık soru S-26).
- `return`, `break`, `continue`, `?` ile bloktan erken çıkıldığında da aynı yıkım sırası çalışır.
- Blok bir **ifadedir**; son ifadesi (satır sonuyla biten ve ardından `}` gelen) bloğun değeridir (7.1). `let x = { let a = 1; a + 1 }` geçersizdir (noktalı virgül yok); doğru yazım:

```cnt
let x = {
    let a = 1
    a + 1
}   // x == 2
```

- Ödünçler kapsamı aşamaz: bir değişkene verilen ödünç, o değişkenin kapsamından uzun yaşayamaz (12.11). Derleyici bunu kapsam analiziyle denetler; açık yaşam süresi yazımı yoktur.

### 5.6 Taşıma ve kopyalama

`let b = a` bağlamasında ne olduğu, `a`'nın türüne bağlıdır:

| `a`'nın türü | Davranış | Sonrasında `a` |
|---|---|---|
| İlkel (`Int`, `Float`, `Bool`, `Char`) | Önemsiz kopya (değer kopyalanır) | Kullanılabilir |
| Demet, `Array`, küçük `struct` (yalnızca ilkel alanlar) | Değer kopyalanır | Kullanılabilir |
| Sahipli türler (`String`, `List`, `Map`, `Set`, `Box`, `Shared`, `StringBuilder`, kullanıcı türleri) | **Taşıma** (move): sahiplik `b`'ye geçer | **Kullanılamaz** (`E03xx`: taşınmış değer kullanıldı) |
| Ödünç türü (`let T`) | Ödünç kopyalanır (işaretçi kopyası) | Kullanılabilir (ödünç kuralına uyulursa) |

```cnt
let s1 = "merhaba".to_string()
let s2 = s1              // taşıma
// print(s1)             // HATA: s1 taşındı
let s3 = s2.clone()      // açık kopya: ikisi de bağımsız
print("{s2} {s3}")       // geçerli
```

- Bir değişkeni **yeniden bağlamak** taşınmış değeri canlandırmaz; yeni bir değer atamak yeni bir sahiplik verir: `var s = "a".to_string(); let t = s; s = "b".to_string(); print(s)` geçerlidir (atama, `s`'ye yeni bir sahip değer verir).
- Taşınan değer bir döngüde kullanılamaz; döngü içinde taşıma gerekiyorsa `.clone()` ya da ödünç (`let T` parametresi) kullanılır.
- Taşınan değerin içindeki bir alan da taşınabilir: `let ad = kisi.ad` (`kisi` kısmen taşınmış olur; `kisi`'nin tamamı artık kullanılamaz, kalan alanları kullanılabilir — kısmi taşıma).
- Kopyala-üzerine-yaz (12.6): büyük değerlerin `let b = a` kopyası derleyici tarafından **ötelenir**; iki değişken aynı belleği paylaşır ve biri değişmeye çalıştığında (yalnızca `var` olan değişebilir) kopya o anda yapılır. Bu, gözlemlenebilir davranışı değiştirmez.

### 5.7 Ödünç verme: `&x`

Bir değişkeni `inout` parametreye vermek için çağrı yerinde `&` kullanılır: `ekle(&liste, 3)`. `let` (salt-okunur) parametreler için `&` isteğe bağlıdır: `uzunluk(&ad)` ve `uzunluk(ad)` aynıdır; biçimlendirici `&` olmadan yazar (önerilir).

```cnt
fn artir(inout x: Int) { x += 1 }

fn ornek() -> Int {
    var n = 41
    artir(&n)        // n == 42
    n
}
```

Kurallar:

- `&` yalnızca bir **değişkeni** (veya değiştirilebilir bir yer ifadesini: `&dizi[0]`, `&nokta.x`, `&liste.ilk`) ödünç alabilir; geçici bir ifadeyi `inout` ödünç alamazsınız: `artir(&(1 + 2))` hatadır (`E03xx`).
- `let` bağlaması `&` ile `inout` verilemez (`E03xx`: değişmez bağlama değiştirilebilir ödünçlenemez).
- **Ödünç çakışması:** Aynı değişken aynı anda ya birden çok salt-okunur ödünç ya da **tek bir** `inout` ödünç alabilir; ikisi bir arada olamaz. Kural derleyici tarafından statik olarak denetlenir (12.9).
- `&` ifadesi bir **ödünç türü** (`inout T`) üretir; ödünç, çağrı süresince (veya bağlandığı kapsam süresince) yaşar.

```cnt
fn ornek2() -> Int {
    var l: List<Int> = [1, 2, 3]
    let r = &l            // r: inout List<Int> ödünç (değişken ödünç türü taslak)
    // ekle(&l, 4)        // HATA: l zaten ödünç verildi (E03xx)
    r.len()
}
```

> **Not:** Ödünç türünde bir değişken (`let r = &l`) 0.1 taslağında geçerlidir ama seyrek kullanılır; ödünçler genellikle doğrudan çağrı argümanı olarak verilir.

### 5.8 Sabitler (`const`)

Sabitler, derleme zamanında hesaplanan, **modül düzeyinde** tanımlanan değerlerdir:

```cnt
const PI: Float = 3.141592653589793
const MAKS_GENISLIK: Int = 1024
const ANAHTAR: String = "cantle-2026"     // String sabitleri 0.1'de desteklenir (taslak)
```

- Biçim: `const AD: Tür = ifade`. Tür **zorunludur** (çıkarım yapılmaz) ve ad `UPPER_SNAKE` olmalıdır (önerilir).
- Sabit ifadesi yalnızca **derleme zamanında hesaplanabilir** olmalıdır: değişmezler, diğer sabitler, temel aritmetik, `if`/`match`, `const fn` (0.1'de yok, Açık soru S-21) ve tür yapıcıları. Çalışma zamanı çağrısı (`std.io.print`, `List::new()` gibi yığın ayıran işlemler) sabit ifadesinde kullanılamaz.
- **Fonksiyon içinde `const` tanımlanamaz** (Taslak karar (T-30)); fonksiyon içinde değişmeyen bir değer için `let` kullanılır. Bu, "sabit" ile "değişmez yerel" arasındaki kavram karışıklığını önler.
- Sabitler `pub const` ile dışa açılabilir. Sabitlerin belleği yoktur; kullanıldıkları yere kopyalanır (değer semantiği).
- `const` aynı zamanda const generik parametresidir (`Array<Int, N>`'de `N: Nat`; 9.9).

### 5.9 Atama bir deyimdir

`x = ifade`, `x += ifade` gibi atamalar bir **deyimdir** (türü `()`), ifade değildir:

- `let a = (b = 1)` geçersizdir; `if x = 1 { }` geçersizdir (koşulda atama yoktur; `==` yazılır).
- Atama ifadesinin **sol tarafı** değiştirilebilir bir yerdir: `var` değişken, alan (`nokta.x = 1.0`), dizi öğesi (`d[i] = 0`), indeksli koleksiyon (`l[0] = 5`), ham işaretçi hedefi (`*p = 1`, `unsafe`).
- Bileşik atamalar (`+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, `>>=`) `x = x op y` anlamına gelir; sağ taraf bir kez değerlendirilir.
- `let` bağlamasına atama derleme hatasıdır (`E03xx`). Aynı değerin yeniden atanması (`x = x`) uyarı üretmez (Taslak karar (T-27)).
- Atama, değer semantiği gereği **kopyalar/taşır**: `a = b` yazıldığında `b` sahipli bir değerse taşınır (sonradan kullanılamaz), ilkel ise kopyalanır. `b`'yi korumak için `a = b.clone()`.

### 5.10 Yaygın hatalar

| Hata | Tanı | Çözüm |
|---|---|---|
| `let x = 1` sonra `x = 2` | `E03xx`: değişmez bağlamaya atama | `var x = 1` |
| `var x: Int` (ilk değersiz) | `E03xx`: ilk değer eksik | İlk değeri tanımda ver |
| Taşınmış değişkeni kullanmak | `E03xx`: taşınmış değer | `.clone()` ya da ödünç ver |
| `let` değişkeni `&` ile `inout` vermek | `E03xx`: değişmez ödünçlenemez | `var` yap |
| Aynı anda `&x` ve `x` kullanmak | `E03xx`: ödünç çakışması | Kullanım sıralarını ayır |
| Fonksiyon içinde `const` | `E00xx`/`E03xx`: sözdizimi | `let` kullan |
| İki satırı noktalı virgülle ayırmak | `E00xx`: beklenmeyen `;` | Noktalı virgülü kaldır |

---

<a id="bolum-6"></a>
## 6. Fonksiyonlar

### 6.1 Tanım biçimi

```text
fn ad(Parametreler) -> DönüşTürü {
    deyimler
    son_ifade
}
```

- `fn` anahtar sözcüğüyle başlar, ardından ad, parantezli parametre listesi, isteğe bağlı `-> DönüşTürü` ve süslü parantezli gövde gelir.
- Gövde bir **bloktur** (ifade); son ifadesi dönüş değeridir (6.3).
- Tek ifadeli gövde de aynı biçimdedir: `fn kare(x: Int) -> Int { x * x }`.
- Fonksiyonlar **üst düzey öğelerdir** (modül içinde tanımlanır). Fonksiyon içinde fonksiyon tanımlanamaz (Taslak karar (T-32)); yerel yardımcı gerekiyorsa kapanış (6.7) kullanılır.
- Adlandırma: `snake_case` (önerilir).
- Fonksiyonlar varsayılan olarak modül içine kapalıdır; dışa açmak için `pub fn` yazılır (13.4).

```cnt
/// Dikdörtgenin alanını hesaplar.
fn alan(en: Float, boy: Float) -> Float {
    en * boy
}

fn main() {
    let a = alan(3.0, 4.5)
    if a > 10.0 { std.io.print("büyük: {a}") }
}
```

### 6.2 Parametreler

Biçim: `ad: Tür`, virgülle ayrılır, son parametreden sonra virgül **konabilir** (izleyen virgül). Parametre türü **her zaman** yazılmak zorundadır; çıkarılmaz.

- Parametre adları çağrıda adlandırılmış argüman olarak da kullanılabilir (6.6).
- Parametreler değişmez bağlamalardır (`let` gibi); gövdede yeniden atanamazlar. Değiştirmek için `inout` (6.4) gerekir. (Bir `sink` parametresi gövdede `var` gibi kullanılabilir.)
- Kullanılmayan parametreler için `_` öneki önerilir: `_kullanilmayan: Int`.
- Varsayılan parametre değerleri 0.1'de **yoktur** (Açık soru S-07).

### 6.3 Dönüş türü ve `return`

- Dönüş türü yazılmazsa `()`'tir (Taslak karar (T-24)); derleyici dönüş türünü gövdeden **çıkarmaz** (Açık soru S-06).
- Bir fonksiyonun gövdesindeki **son ifade** dönüş değeridir. `return` yalnızca **erken** dönüş için kullanılır:

```cnt
fn isaret(x: Int) -> Int {
    if x < 0 { return -1 }
    if x > 0 { return 1 }
    0
}
```

- `return ifade` ifadesinin türü `Never`'dır (4.6). `return` (ifadesiz) `()` döndürür ve yalnızca dönüş türü `()` olan fonksiyonda kullanılır.
- Dönüş değeri sahiplik kurallarına tabidir: sahipli bir yerel değeri döndürmek onu **taşır** (geçerlidir); bir parametreye ödünç verilmiş bir değeri döndürmek için dönüş türü `let T` olmalıdır ve ödünç, parametreye bağlanır (12.11).
- `return` kapanış içinde kullanılırsa **kapanıştan** döner, kapsayan fonksiyondan değil (Taslak karar (T-33)).
- Dönüş türü `()` olan fonksiyonda son ifadenin `()` olması gerekir; son ifade bir değer üretiyorsa hata verilir (`E02xx`: beklenen `()`, bulunan `Int`). Son ifadenin noktalı virgülle atılması diye bir şey yoktur; değeri atmanın yolu `let _ = ifade` (5.4) yazmaktır.

### 6.4 Parametre modları

| Mod | Yazım | Çağrıda | Anlamı |
|---|---|---|---|
| Ödünç (salt-okunur, varsayılan) | `x: T` veya `x: let T` | `f(x)` / `f(&x)` | Okur; değeri saklayamaz, döndüremez (parametre ödüncü döndürülebilir, 12.11) |
| Değiştirilebilir ödünç | `x: inout T` | `f(&x)` | Yerinde değiştirir; `x` `var` olmalı |
| Sahiplik | `x: sink T` | `f(x)` | Sahipliği alır; çağıranda tükenir |
| Alıcı (metot) | `self`, `inout self`, `sink self`, `borrow self` | `o.m()` | 6.5 |

```cnt
fn doldur(inout tampon: List<Int>, deger: Int, adet: Int) {
    var i = 0
    while i < adet {
        tampon.push(deger)
        i += 1
    }
}

fn topla(sink liste: List<Int>) -> Int {
    var t = 0
    for x in liste { t += x }
    t
}

fn ornek() -> Int {
    var l: List<Int> = []
    doldur(&l, 7, 3)
    topla(l)        // l taşındı
}
```

### 6.5 Metotlar ve `self` alıcıları

Metotlar `impl` bloğu içinde tanımlanır (9.10, 10.6). İlk parametre `self` olur ve dört biçimdedir:

| Alıcı | Anlamı | Çağrı |
|---|---|---|
| `self` | Salt-okunur ödünç (değer türlerinde değerin kopyası değil, ödünç) | `o.m()` — `o` `let` veya `var` olabilir |
| `inout self` | Değiştirilebilir ödünç | `o.m()` — `o` `var` olmalı |
| `sink self` | Sahipliği alır (tüketici metot) | `o.m()` — `o` taşınır |
| `borrow self` | `self` ile eşdeğerdir (Taslak karar (T-31); Açık soru S-02) | `o.m()` |

- `self` **adlı** bir parametredir; gövdede `self.alan` ile erişilir. `self` yeniden bağlanamaz, `inout self` de olsa `self = baska` yazılamaz.
- `inout self` alan bir metotta `self.x = 1` alanı değiştirir.
- Alıcısız (ilişkili) fonksiyonlar `impl` içinde ilk parametresi `self` olmayan `fn`'lerdir ve `Tür::ad(...)` ile çağrılır: `Nokta::sifir()` (Taslak karar (T-38): tür düzeyindeki ilişkili öğeler ve enum varyantları `::` ile; değerlerin alan/metotları ve modül yolları `.` ile — `std.io.print`, `geo.Nokta`. Bu ayrım Açık soru S-04'tedir).
- `impl` blokları yalnızca türün tanımlandığı **modülde** yazılabilir (Taslak karar (T-37)); yabancı türlere metot eklenemez (10.7'deki genişletme arayüzleri hariç).

```cnt
struct Sayac {
    deger: Int,
}

impl Sayac {
    fn yeni() -> Sayac { Sayac { deger: 0 } }        // ilişkili fonksiyon

    fn artir(inout self) {                            // değiştirir
        self.deger += 1
    }

    fn oku(self) -> Int { self.deger }                // okur
    fn al(sink self) -> Int { self.deger }            // tüketir
}

fn ornek() -> Int {
    var s = Sayac::yeni()
    s.artir()
    s.artir()
    let son = s.oku()
    s.al() + son
}
```

### 6.6 Adlandırılmış argümanlar

Çağrıda argümanlar `ad: deger` biçiminde adlandırılabilir:

```cnt
fn dikdortgen_ciz(genislik: Int, yukseklik: Int, renk: Renk, dolgu: Bool) { todo() }

fn ornek() {
    dikdortgen_ciz(120, 80, renk: kirmizi, dolgu: true)
    dikdortgen_ciz(genislik: 120, yukseklik: 80, renk: kirmizi, dolgu: false)
}
```

Kurallar:

- Adlandırılmış argümanlar **konumsal argümanlardan sonra** gelir (Taslak karar (T-34)); `f(a: 1, 2)` geçersizdir.
- Adlandırılmış argümanlar **parametre sırasına göre** yazılmak zorundadır (Taslak karar (T-35)); sıra karıştırılamaz (Açık soru S-17).
- Bir çağrıda konumsal ve adlandırılmış argümanlar karışabilir, ancak her parametre bir kez verilir; eksik veya fazla argüman hatadır.
- Adlandırılmış argüman kullanmak parametre adını **API'nin parçası** yapar; parametre adı değiştirmek kırıcı değişikliktir (önerilir: `pub` API'lerde parametre adlarını belgelenmiş sayın).
- Kapanışlarda adlandırılmış argüman yoktur (parametre adları yoktur).

### 6.7 Kapanışlar (anonim fonksiyonlar)

Biçim: `|parametreler| ifade`, `|| ifade` (parametresiz) veya bloklu gövdeyle `|parametreler| { deyimler }`. Kapanışta dönüş türü **yazılmaz**; tür, gövdeden çıkarılır.

```cnt
let iki_kat = |x: Int| x * 2
let toplam = |a: Int, b: Int| { a + b }
let sabit = || 42
let yazdir = |x| { std.io.print("deger: {x}") }   // parametre türü bağlamdan çıkarılır
```

- Parametre türleri, kapanış beklenen bir fonksiyon türü bağlamında veriliyorsa çıkarılabilir; yoksa yazılmak zorundadır.
- Gövde tek ifadeyse `{}` gerekmez; çok deyimliyse `{}` zorunludur ve son ifade dönüş değeridir.
- **Yakalama:** Kapanış, çevresindeki değişkenleri **ödünçle** yakalar (Taslak karar (T-36); plan §6.4: "closure ... ödünç yakalar"). Yakalama listesi yazılmaz; hangi değişkenlerin yakalandığını derleyici çıkarır.
  - Salt-okunur kullanılan değişken salt-okunur ödünçlenir; değiştirilen değişken `inout` ödünçlenir (kapsayan değişken `var` olmalıdır).
  - Kapanışın ödünçleri, kapanış **çağrıldığı sürece** geçerlidir; kapanış bir değişkende saklanırsa ödünçler o değişkenin kapsamına kadar yaşar.
- **Kaçan kapanış:** Kapsamından dışarı döndürülen veya bir yapıya konan kapanış, yakaladığı değişkenlerden daha uzun yaşayamaz; sahipli yakalama (`move` anahtar sözcüğü) 0.1'de **yoktur** (Açık soru S-18). Kaçması gereken bir işlev için adlandırılmış fonksiyon (`fn(...)`) veya `sink` parametreli bir tür kullanılır.
- `return` kapanış içinde kapanıştan döner (T-33). Kapanış içinde `break`/`continue` yalnızca kapanış içindeki bir döngüye ait olabilir; dış döngüye ait olamaz.
- Kapanış türü anonimdir; taşınabilir bir değerdir ve kopyalanamaz. `fn(...)` türüne yalnızca yakalaması yoksa dönüşür (4.11). Generik parametreler yalnızca arayüz sınırı alabildiği için (6.9) "herhangi bir kapanış" parametresi 0.1'de `fn(...)` ile yazılır ve yakalamayan kapanışlarla çağrılır; yakalayan kapanışı parametre olarak geçirmek Açık soru S-18'dedir.

```cnt
fn uygula<T>(x: T, f: fn(T) -> T) -> T { f(x) }

fn ornek() -> Int {
    var sayac = 0
    let artir = || {
        sayac += 1
        sayac
    }
    let sonuc = uygula(10, |x| x + 1)   // yakalamayan kapanış: fn(Int) -> Int
    artir()
    sonuc + sayac
}
```

> **Uyarı:** `artir` kapanışı `sayac`'ı `inout` ödünçler. Aynı kapsamda `sayac`'ı başka bir yerde okumak veya başka bir kapanışa yakalatmak, `artir` yaşadığı sürece ödünç çakışmasına (`E03xx`) yol açar: `artir` çağrılmadığında bile ödüncü tutar. Ödünçlerin kapsamı, kapanışın bağlandığı kapsamdır.

### 6.8 Sondaki (trailing) kapanış

Bir fonksiyonun **son parametresi** kapanış (fonksiyon türü veya anonim kapanış) ise, çağrıda parantez dışında `{ ... }` bloğu olarak verilebilir (3.3 kural 11):

```cnt
fn tekrarla(adet: Int, is: fn(Int)) {
    var i = 0
    while i < adet {
        is(i)
        i += 1
    }
}

fn ornek() {
    tekrarla(3) { |i| std.io.print("adım {i}") }
    // eşdeğeri: tekrarla(3, |i| std.io.print("adım {i}"))
}
```

- Sondaki kapanış parantez içindeki son argümanı **atlamayı** gerektirir; ikisi birlikte verilemez.
- Parantez içindeki kapanış `|x| ...` biçiminde yazılır; sondaki kapanışta da aynı biçim kullanılır.
- `Canvas(size: (240, 140), on_draw: |g| { ... })` gibi **adlandırılmış** kapanış argümanları sondaki kapanış kuralından etkilenmez; parantez içinde kalırlar (2.7'deki örnek).

### 6.9 Generik fonksiyonlar

```cnt
fn kimlik<T>(x: T) -> T { x }
fn cift<A, B>(a: A, b: B) -> (A, B) { (a, b) }
fn en_buyuk<T: Ord>(a: T, b: T) -> T { if a.cmp(b) >= 0 { a } else { b } }
```

- Tür parametreleri `<...>` içinde virgülle ayrılır; her biri isteğe bağlı bir arayüz sınırı (`T: Ord`) alabilir. Birden çok sınır `+` ile yazılır: `<T: Eq + Hash>` (sınır sözdizimi taslak; 10.6).
- **Monomorfizasyon:** Generik fonksiyon, her farklı tür argümanı için ayrı ayrı derlenir (plan §7.6). Çalışma zamanında tür bilgisi taşınmaz; `any` (4.14) 0.2'ye kadar yoktur.
- Tür argümanları çağrıda çıkarılır: `kimlik(5)`. Açıkça vermek için türbofış kullanılır: `kimlik::<Int>(5)` (T-60; ifade konumunda `<...>` karşılaştırma ile karışacağı için `::<>` zorunludur).
- Generik fonksiyonların içinde `T` üzerinde yalnızca sınırlarındaki arayüzlerin metotları çağrılabilir; sınır yoksa yalnızca taşıma/kopyalama/ödünç işlemleri yapılabilir.
- Const generikler de desteklenir: `fn sifir_dizi<N: Nat>() -> Array<Int, N> { ... }` — gövde `N` üzerinde hesaplama yapabilir (0.1'de `Array` için, 9.9).

### 6.10 Aşırı yükleme yoktur

Aynı modülde aynı adla iki fonksiyon (parametre sayısı/türü farklı olsa bile) tanımlanamaz: `E02xx` "yinelenen tanım". Farklı davranış için farklı ad (`yaz_int`, `yaz_float`) veya arayüz metodu (10.6) kullanılır. Metotlar da aynı `impl` bloğunda aynı adla iki kez tanımlanamaz.

### 6.11 Özyineleme

Fonksiyonlar kendini çağırabilir; karşılıklı özyineleme modül içinde serbesttir (bildirim sırası önemli değildir). Dönüş türü yazılmadığında özyineleme `()` döndürmeli kabul edilir; değer döndüren özyinelemeli fonksiyonda dönüş türü **yazılmak zorundadır**.

Cantle **kuyruk çağrısı optimizasyonunu garanti etmez** (Taslak karar (T-46)); derin özyineleme yığın taşmasına (panik) yol açabilir. Büyük döngüler `while`/`for` ile yazılır (önerilir).

```cnt
fn faktoriyel(n: Int) -> Int {
    if n <= 1 { return 1 }
    n * faktoriyel(n - 1)
}
```

### 6.12 Yabancı fonksiyon bildirimleri

C ABI'sine bağlanan fonksiyonlar `extern "c"` bloğunda bildirilir ve yalnızca `unsafe` içinde çağrılır (15.2):

```cnt
extern "c" {
    fn abs(girdi: Int32) -> Int32
}

fn mutlak(x: Int32) -> Int32 {
    unsafe { abs(x) }
}
```

### 6.13 `main` fonksiyonu

Çalıştırılabilir bir paketin giriş noktası `main`'dir:

```cnt
fn main() {
    std.io.print("Merhaba, Cantle!")
}
```

- `main` parametresizdir ve `()` döndürür. Komut satırı argümanları `std.env.args() -> List<String>` ile okunur (Taslak karar (T-39)); `fn main(args: List<String>)` yazılmaz.
- `main`'in `Result<(), Hata>` döndürmesine izin verilip verilmeyeceği Açık soru S-22'dedir; 0.1 taslağında `main` yalnızca `()` döndürür, hatalar `main` içinde ele alınır veya `panic` edilir.
- `main` yalnızca **ikili (binary) hedefin** kök modülünde bulunur; kütüphane paketlerinde `main` yoktur. Bir pakette birden çok `main` olabilir (her ikili hedefin kendi kök dosyasında; `Cantle.toml` `[[bin]]`).
- `main` `pub` olmak zorunda değildir; olamaz da (görünürlük uyarısı).
- `main` çalışırken yakalanmayan bir panik olursa süreç sıfır dışı kodla sonlanır (11.7).

### 6.14 Görünürlük ve belgeleme

- `pub fn`, `pub struct`, `pub enum`, `pub interface`, `pub const`, `pub type`, `pub mod` öğeyi modülün dışına açar (13.4). `pub(crate)` 0.1'de yoktur (Açık soru S-11).
- Bir `pub` öğenin imzasındaki tüm türler de erişilebilir olmalıdır ("özel tür sızdırma" hatası `E02xx`).
- `///` doküman yorumları öğeye bağlanır ve `cantle doc` ile üretilen belgeye girer (14.x). `pub` öğelerde doküman yorumu önerilir; `#![warn(missing_docs)]` benzeri bir lint 0.1'de yoktur (Açık soru).

### 6.15 Kural özeti

| Soru | Yanıt |
|---|---|
| Parametre türü çıkarılır mı? | Hayır; her parametre türü yazılır |
| Dönüş türü çıkarılır mı? | Hayır; yazılmazsa `()` |
| Son ifade dönüş değeri midir? | Evet |
| Fonksiyon içinde fonksiyon? | Hayır (kapanış kullanın) |
| Aşırı yükleme? | Yok |
| Varsayılan parametre? | 0.1'de yok (S-07) |
| Adlandırılmış argüman? | Var; konumsallardan sonra, parametre sırasında |
| Kapanışlar neyi yakalar? | Ödünçle (T-36); `move` yok (S-18) |
| `main` argümanları? | `std.env.args()` |

---

<a id="bolum-7"></a>
## 7. İfadeler ve İşleçler

### 7.1 Bloklar ve ifade odaklı dil

Cantle **ifade odaklıdır** (plan §5.2): `if`, `match`, blok `{ ... }` ve döngüler birer ifadedir ve değer üretir. Bir bloğun değeri **son ifadesinin** değeridir; blok boşsa veya son öğesi bir deyimse (atama, `let`, döngü) değeri `()`'tir.

```cnt
fn kategori(yas: Int) -> String {
    let etiket = if yas < 13 {
        "çocuk"
    } else if yas < 20 {
        "genç"
    } else {
        "yetişkin"
    }
    etiket.to_string()
}
```

Kurallar:

- Blok `{ ... }` içindeki deyimler satır sonuyla ayrılır (2.7); noktalı virgül yoktur.
- Bir değeri kullanmadan atmak için `let _ = ifade` yazılır. Bir bloğun ortasındaki ifade değeri `()` değilse ve kullanılmıyorsa **uyarı** verilir (`W0xxx`: kullanılmayan değer); `let _ =` bu uyarıyı susturur.
- `if`, `match`, `while`, `for`, `loop`, `{ ... }` bir **ifadenin başında** ya da bir işlecin sağında geçebilir: `let x = if kosul { 1 } else { 2 }`, `let y = (if a { 1 } else { 2 }) + 3`.
- Bir `if` ifadesinin değer üretmesi için **her iki dalının** aynı türe sahip olması gerekir; `else` yoksa değeri `()`'tir ve yalnızca deyim olarak kullanılabilir.
- `match` kolları da aynı türü üretmek zorundadır (bir kol `Never` ise istisna).

### 7.2 Öncelik ve birleşim tablosu

Yüksek numara daha sıkı bağlanır. Aynı düzeydeki işleçler **soldan sağa** birleşir; istisnalar tabloda belirtilmiştir.

| # | Düzey | İşleçler | Birleşim |
|---|---|---|---|
| 1 | Birincil | değişmezler, adlar, `( ifade )`, blok, `if`, `match`, döngüler, kapanış, demet `(a, b)`, dizi `[a, b]`, yapı değişmezi | — |
| 2 | Sonek | `f(...)`, `a.b`, `a[i]`, `f()?`, `x.await` (0.3), `f(a) { ... }` (sondaki kapanış) | Soldan sağa |
| 3 | Tekli önek | `-`, `!`, `~`, `*` (deref), `&` (adres/ödünç), `return`, `break`, `continue`, `await` (0.3) | Sağdan sola |
| 4 | Çarpma | `*`, `/`, `%` | Soldan sağa |
| 5 | Toplama | `+`, `-` | Soldan sağa |
| 6 | Kaydırma | `<<`, `>>` | Soldan sağa |
| 7 | Bit düzeyi ve | `&` | Soldan sağa |
| 8 | Bit düzeyi özel veya | `^` | Soldan sağa |
| 9 | Bit düzeyi veya | `\|` | Soldan sağa |
| 10 | Karşılaştırma | `==`, `!=`, `<`, `<=`, `>`, `>=` | **Zincirlenemez** (7.4) |
| 11 | Mantıksal ve | `&&` | Soldan sağa, kısa devre |
| 12 | Mantıksal veya | `\|\|` | Soldan sağa, kısa devre |
| 13 | Aralık | `..<`, `..=` | Zincirlenemez |
| — | Atama (deyim düzeyi) | `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `\|=`, `^=`, `<<=`, `>>=` | **Sağdan sola** |
| — | Kapanış | `\|x\| gövde` | Gövde, kapanışın sonuna kadar uzanır |

**Notlar:**

- Bitsel işleçler (`&`, `^`, `|`, kaydırma) karşılaştırmadan **daha sıkı** bağlanır (Taslak karar (T-42)): `a & b == 0` = `(a & b) == 0`. Bu, C'deki öncelik tuzağından bilinçli bir sapmadır. Karşılaştırmanın sağında bit işleci kullanmak için parantez gerekir: `a == (b & 0xFF)`.
- Mantıksal işleçler karşılaştırmadan **daha gevşek** bağlanır: `a < b && c < d` = `(a < b) && (c < d)`.
- Aralık işleçleri mantıksal işleçlerden daha gevşek bağlanır: `for i in 0..<n` içinde `n` aralığın parçasıdır. `a && b` bir aralık olamaz.
- Kapanışın gövdesi, kapanışın sonuna kadar uzanır ve onu çevreleyen virgül, `)`, `]`, `}` veya satır sonu ile biter. Böylece `f(|x| x + 1, 2)` çağrısı `f((|x| x + 1), 2)` olarak ayrıştırılır; gövdede virgül kullanmak için parantez gerekir: `f(|x| (x, x + 1))`.

### 7.3 Aritmetik işleçler

`+`, `-`, `*`, `/`, `%` tamsayı ve kayan nokta türlerinde tanımlıdır (4.3). Tekli `-` işareti tersine çevirir; tekli `+` yoktur (yazmak hatadır).

- İşleçler yalnızca **aynı türdeki** işlenenlerle çalışır; karışık türler hatadır.
- Tamsayı taşması paniktir (T-61); sıfıra bölme paniktir.
- `String` için `+` yoktur (T-41). `List` için `+` yoktur (birleştirme `.extend(...)` veya `List::concat` taslak).
- Operatör aşırı yükleme 0.1'de yoktur (Açık soru S-19); kullanıcı türleri için `.topla(...)` gibi adlı metotlar kullanılır.

### 7.4 Karşılaştırma işleçleri

`==`, `!=` `Eq` uygulayan türlerde; `<`, `<=`, `>`, `>=` `Ord` uygulayan türlerde tanımlıdır. Sonuç `Bool`'dur.

- **Zincirleme yoktur:** `a < b < c` sözdizimi/semantik hatadır (`Bool` ile `Int` karşılaştırılamaz); `a < b && b < c` yazılır.
- `==` ile `!=` türleri aynı olmak zorundadır; `1 == 1.0` hatadır.
- Referans/ödünç türleri karşılaştırılırken **değer** karşılaştırılır (işaretçi adresi değil).
- `Float` karşılaştırmaları IEEE anlamındadır; `NaN` ile tüm karşılaştırmalar `false`'tur (`x != x` `NaN` için `true`'dur).

### 7.5 Mantıksal işleçler

`&&`, `||` ve `!` yalnızca `Bool` üzerinde çalışır ve **kısa devre** yapar: `a && b`'de `a` `false` ise `b` değerlendirilmez; `a || b`'de `a` `true` ise `b` değerlendirilmez. Bu, `x != null && x.deger > 0` gibi kalıpları mümkün kılar — ancak Cantle'de `null` yalnızca `unsafe`'tedir; güvenli kalıp `if let Some(x) = x { ... }` (7.10) veya `x.is_some() && x.unwrap() > 0` (kısa devre sayesinde güvenli) şeklindedir.

`!` işleci yalnızca `Bool`'da mantıksal değildir; tamsayılarda bit düzeyi değil için `~` kullanılır (7.6).

### 7.6 Bitsel işleçler

`&`, `|`, `^`, `~` (tekli), `<<`, `>>` tamsayı türlerinde tanımlıdır. Kaydırma miktarı aynı türden bir tamsayı olmalıdır; kaydırma miktarı bit genişliğinden büyük veya eşitse **panik** (Taslak karar; S-10'da gözden geçirilecek). Aritmetik sağ kaydırma (`>>`) işaretli türlerde işareti korur (ikiye tümleyen aritmetik kaydırma); mantıksal kaydırma için `x.rotate_right(n)` / `x.wrapping_shl` gibi açık yöntemler vardır.

```cnt
fn bayraklari_oku(secenekler: UInt32) -> (Bool, Bool) {
    let okunabilir = (secenekler & 0b001) != 0
    let yazilabilir = (secenekler & 0b010) != 0
    (okunabilir, yazilabilir)
}
```

### 7.7 Atama işleçleri

Atama (`=`) ve bileşik atamalar (`+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, `>>=`) **deyimdir**, türü `()`'tir, sağdan sola birleşir (5.9). `a = b = c` geçersizdir (çünkü `b = c` bir değer üretmez). Atamanın sol tarafı değiştirilebilir bir yer olmak zorundadır.

### 7.8 `?` hata yayma işleci

`ifade?` biçimindedir. `ifade` `Option<T>` veya `Result<T, E>` olmalıdır:

- `Option<T>` için: `Some(v)` ise `v` üretir; `None` ise kapsayan fonksiyondan `None` döner (fonksiyon `Option<U>` döndürmelidir).
- `Result<T, E>` için: `Ok(v)` ise `v` üretir; `Err(e)` ise kapsayan fonksiyondan `Err(donusturulmus)` döner. Dönüşüm `From` arayüzüyle yapılır: kapsayan fonksiyon `Result<U, E2>` döndürüyorsa `E2: From<E>` olmalıdır (plan §15.2; S-29). Aynı türse dönüşüm özdeştir (`From<T> for T`).

```cnt
fn ilk_sayi(metinler: List<String>) -> Option<Int> {
    let ilk = metinler.first()?          // boşsa None döner
    ilk.parse_int()?                     // ayrıştırılamazsa None döner
}

fn dosya_boyu(yol: String) -> Result<Int, FsError> {
    let icerik = std.fs.read_string(yol)?
    Ok(icerik.len())
}
```

Kurallar:

- `?` yalnızca dönüş türü `Option` veya `Result` olan bir fonksiyonun gövdesinde (veya kapanışta, kapanışın dönüşü aynı türse) kullanılır; `main`'de kullanılamaz (S-22).
- `?` bir `Option`'ı `Result`'a (veya tersini) dönüştürmez; `ok_or`/`ok_or_else` ile açıkça çevrilir: `metinler.first().ok_or(FsError::Bos)?`.
- Farklı hata türleri `From` ile birleştirilir (`impl From<IoHata> for UygulamaHatasi`) veya `.map_err(|e| ...)` ile açıkça dönüştürülür (11.4).
- `?` bir sonek işleçtir (öncelik 2); `f()?.alan` = `(f()?).alan`.
- `?` ile taşınan hata değeri **taşınır** (sahipliğini kapsayan fonksiyona devreder).

### 7.9 Tür dönüşümleri

0.1'de tür dönüşümü **açık metotlarla** yapılır; `as` anahtar sözcüğü yoktur (Açık soru S-09):

| Dönüşüm | Örnek |
|---|---|
| Tamsayı genişletme/daraltma | `x.to_int()`, `x.to_int32()`, `x.to_uint8()` (daraltma doygun, T-43) |
| Denetimli daraltma | `x.try_to_uint8() -> Option<UInt8>` (T-17) |
| Tamsayı ↔ kayan nokta | `x.to_float()`, `x.to_float32()`, `f.to_int()` (sıfıra kırpar) |
| Karakter ↔ tamsayı | `c.to_int() -> Int`, `Char::from_int(n) -> Option<Char>` |
| Sayı → metin | `x.to_string() -> String` (veya `"{x}"`) |
| Metin → sayı | `s.parse_int() -> Option<Int>`, `s.parse_float() -> Option<Float>` |
| `String` ↔ `StringView` | `s.to_view()` / `v.to_string()` (ödünçten `StringView`'e örtük geçiş vardır, 4.5) |
| Bit deseni | `f.to_bits() -> UInt64`, `Float.from_bits(u: UInt64) -> Float` |

- `From` arayüzü ve `x.into()` dönüşümü 0.1'de **yoktur** (Taslak karar; S-29 ile birlikte değerlendirilecek). Tür dönüşümleri standart kütüphanedeki adlandırılmış metotlarla yapılır; kullanıcı türleri için `to_*` adlı metotlar yazılır (önerilir).
- Dönüşüm metotları **kayıp** içeriyorsa adı `try_to_*` veya `to_*` (doygun) olur; sessiz kayıp yapan bir metot adlandırılmaz (öneri).

### 7.10 `if`, `if let`, `else if`, `else`

```text
if kosul {
    ...
} else if baska_kosul {
    ...
} else {
    ...
}
```

- Koşul `Bool` olmak zorundadır (4.4); parantez gerekmez. Koşul ile gövde arasındaki `{` blok başlatır (3.3 kural 1).
- `if` bir ifadedir: `else` varsa değeri iki dalın ortak türüdür; yoksa `()`'tir.
- `else if` zinciri serbesttir; `else` isteğe bağlıdır.

**`if let` desen bağlaması:**

```cnt
if let Some(deger) = sozluk.get("anahtar") {
    std.io.print("bulundu: {deger}")
} else {
    std.io.print("yok")
}
```

- `if let DESEN = IFADE { ... }`: ifade desenle eşleşirse blok çalışır ve desenin bağladığı adlar blok içinde geçerlidir; eşleşmezse `else` dalı (varsa) çalışır.
- `else if let ...` zinciri yazılabilir.
- `if let` ifadesinin değeri 0.1'de her zaman `()`'tir (iki dalın bağlamaları farklıdır); değer gerekiyorsa `match` kullanılır (7.12).
- Bağlamalar yalnızca `if let` bloğunda geçerlidir; `else` dalında görünmez.

### 7.11 Metin enterpolasyonu ve biçimlendirme

Metin değişmezleri içinde `{ifade}` ve `{ifade:belirteç}` yazılabilir (2.5.5). Enterpolasyon **derleme zamanında** çağrılara dönüştürülür: belirteçsiz `{}` türün `Show` uygulamasını, belirteçli `{:...}` ise `Format` uygulamasını çağırır (4.18, 10.7).

**Biçim belirteci sözdizimi (Taslak karar (T-44); ayrıntılar S-41):**

```
[[dolgu]hizalama][isaret][#][0][genislik][.hassasiyet][tur]
```

| Bileşen | Değerler | Örnek |
|---|---|---|
| Dolgu + hizalama | `<` sola, `>` sağa, `^` ortaya; dolgu karakteri hizalamadan hemen önce (varsayılan boşluk) | `{:>8}`, `{:*^10}` |
| İşaret | `+` (pozitifte de `+`), `-` (varsayılan) | `{:+}` |
| `#` | Alternatif biçim: sayı tabanı öneki (`0x`, `0b`, `0o`) | `{:#x}` |
| `0` | Sıfır dolgusu (genişliğe kadar) | `{:08}` |
| Genişlik | En az karakter sayısı (ondalık) | `{:8}` |
| Hassasiyet | Kayan noktada ondalık basamak sayısı; metinde en fazla karakter | `{:.3}`, `{:.10}` |
| Tür | `s` metin (varsayılan), `x`/`X` onaltılık, `b` ikilik, `o` sekizlik, `e`/`E` bilimsel, `%` yüzde | `{:x}`, `{:%}` |

```cnt
use std.io.print

fn ornek() {
    let x = 3.14159
    let n = 255
    let ad = "Cantle"
    print("{x:.2}")            // "3.14"
    print("{x:>10.3}")         // "     3.142"
    print("{x:010.3}")         // "000003.142"
    print("{n:#x}")            // "0xff"
    print("{n:b}")             // "11111111"
    print("{ad:^10}")          // "  Cantle  "
    print("{ad:.3}")           // "Can"
    print("{0.125:%}")         // "12.50%"
    print("{{düz}}")           // "{düz}"
}
```

Kurallar:

- `{}` için tür `Show` uygulamalıdır; herhangi bir biçim belirteci verildiğinde `Format` gerekir. Eksikse derleme hatasıdır (`E02xx`).
- İlkel sayı türleri `Format`'ı standart kütüphanede hazır uygular; kullanıcı türleri için `{:>8}` gibi bir belirteç `Format` olmadan kullanılamaz (S-41).
- Biçim belirteci **değişmez** olmak zorundadır; çalışma zamanında hesaplanan genişlik için `"{x:>genislik}"` gibi iç içe biçim 0.1'de **yoktur** (S-41).
- Enterpolasyonda ifade içinde `:` kullanılamaz (biçim belirteci başlatır); `:` gereken yerlerde ifadeyi parantezlemek de çözmez — ifadeyi önce bir değişkene bağlayın: `let a = if b { 1 } else { 2 }` sonra `"{a}"`. (Üçlü işleç olmadığından `:` yalnızca tür belirtimi ve adlandırılmış argümanlarda görülür; bunlar enterpolasyon ifadesinde geçemez.)
- Enterpolasyon yalnızca düz metin değişmezlerinde çalışır; `r"..."` ham metinlerinde çalışmaz (2.5.7).

### 7.12 `match` ifadesi

```cnt
let ad = match durum {
    Durum::Baslangic => "başlıyor",
    Durum::Calisiyor(yuzde) if yuzde > 90 => "bitmek üzere",
    Durum::Calisiyor(_) => "çalışıyor",
    Durum::Hata(kod) => "hata {kod}",
}
```

- `match ifade { kol, kol, ... }` — her kol `desen [if guard] => ifade` biçimindedir. Kollar virgülle ayrılır; **blok gövdesi olan kollarda virgül isteğe bağlıdır** (Taslak karar (T-49); S-32).
- `match` bir **ifadedir**; tüm kolların türü aynı olmalıdır (bir kol `Never` ise dışarıda kalır).
- **Kapsayıcılık (exhaustiveness):** Kollar ifadenin tüm olası değerlerini kapsamak zorundadır; eksik desen derleme hatasıdır (`E04xx`: kapsanmayan desen). Joker `_` veya bir bağlama en sona konabilir.
- `if guard` yalnızca desenin bağladığı adlara erişir; guard `Bool` olmalıdır.
- `match` ifadesi **sahipliği** ele alır: eşlenen değer sahipliyse (bir değişken) ve desen bir bağlama içeriyorsa değer taşınır; değer bir ödünçse (bir parametre) bağlamalar ödünç olur (Taslak karar (T-48)). Ödünç eşlemede `let` desenli bağlamalar kopya değil ödünç üretir.
- Desen türleri, aralıklar, kapsayıcı desenler ve `@` bağlaması için 9.6.

### 7.13 Döngüler

**`while`** — koşul doğruyken yineler:

```cnt
var i = 0
while i < 10 {
    i += 1
}
```

**`for ... in`** — bir `Iterable<T>` üzerinde yineler:

```cnt
fn ornek(liste: List<Int>) {
    for x in liste { std.io.print("{x}") }
    for (i, x) in liste.iter().enumerate() { std.io.print("{i}: {x}") }
    for i in 0..<10 { std.io.print("{i}") }
}
```

- `for DESEN in IFADE { gövde }` — `DESEN` bir desendir: `for x in ...`, `for (a, b) in ...`, `for _ in ...`.
- Yinelenen değerin sahipliği: `for x in liste` ifadesinde `liste` bir değişkense **ödünçlenir** (kopyalanmaz); `x` her yinelemede öğenin salt-okunur ödüncüdür. Değiştirmek için `liste.iter_mut()` kullanılır ve `x` değiştirilebilir bir bağ olur (T-47). Bu davranışın kesinleşmesi Açık soru S-16'dadır.
- `for` gövdesinde `x` yineleme başına yeni bir bağlamadır; gövdede `x` gölgelenebilir.

**`loop`** — sonsuz döngü (taslak, T-12; Açık soru S-01):

```cnt
loop {
    let satir = oku()?
    if satir.is_empty() { break }
    isle(satir)
}
```

**`break` ve `continue`:**

- `break` içinde bulunduğu en yakın döngüden çıkar; `continue` sonraki yinelemeye geçer. İkisinin de türü `Never`'dır.
- 0.1 taslağında `break` bir değer **taşımaz**; döngülerin türü `()`'tir. Değer üreten döngü kalıbı için `let sonuc = match ...` veya `var` biriktirici kullanılır.
- **Etiketler (taslak):** `'etiket: while ...` ve `break 'etiket`, `continue 'etiket` yazılabilir (T-12). Etiketler iç içe döngülerde dış döngüye çıkmak içindir.

```cnt
fn ornek(satirlar: List<List<Int>>) {
    'dis: for satir in satirlar {
        for hücre in satir {
            if hücre == 0 { continue 'dis }
            if hücre < 0 { break 'dis }
        }
    }
}
```

### 7.14 Blok ifadeleri

- **Çıplak blok** `{ deyimler }`: yeni bir kapsam açar, değeri son ifadesidir. Değişkenlerin kapsamını daraltmak için kullanılır (önerilir).
- **`unsafe { ... }`**: güvenli olmayan işlemler (ham işaretçi deref, `extern "c"` çağrısı, `null`, `@repr(c)` birleşimi) yalnızca bu blokta yapılabilir (12.16, 15). Blok bir ifadedir ve değer üretir: `let x = unsafe { *p }`. `unsafe` yalnızca **kapsamı işaretler**; içindeki kuralların doğruluğu programcının sorumluluğundadır.
- **`region ad { ... }`** (0.2): bölge tahsisi yapan blok; blok çıkışında bölgedeki tüm `Arena` bellekleri toplu olarak serbest bırakılır (12.14). 0.1'de ayrıştırılır, reddedilir.
- Bloklar **ifade konumunda** geçebilir: `let x = { ... }` veya bir çağrı argümanı olarak. Çok deyimli bir blok argümanı çok satırlı yazılır:

```cnt
let sonuc = hesapla({
    let a = 1
    let b = 2
    a + b
})
```

```cnt
fn ornek(ham: *Int) -> Int {
    let deger = unsafe { *ham }     // unsafe blok ifade olarak
    let toplam = {
        let a = deger + 1
        let b = a * 2
        a + b
    }
    toplam
}
```

### 7.15 `return`, `break`, `continue` ve `Never`

- `return [ifade]` bulunduğu fonksiyondan (veya kapanıştan, T-33) döner; türü `Never`'dır. Değersiz `return` yalnızca `()` döndüren fonksiyonda.
- `break`, `continue` türü `Never`'dır ve yalnızca döngü içinde kullanılır.
- `panic(mesaj)`, `todo()`, `unreachable()`, `assert(koşul)` (başarısız olursa) ifadelerinin türü `Never`'dır (11.7). Bu nedenle bir `match` kolunda veya `if` dalında `Never` üreten bir ifade, diğer dalla aynı türü üretmek zorunda değildir.

```cnt
fn olmayan(kod: Int) -> String {
    match kod {
        0 => "sıfır",
        1 => "bir",
        _ => unreachable("kod yalnızca 0 veya 1 olabilir"),
    }
}
```

### 7.16 Aralıklar, indeksleme ve dilimleme

- **İndeksleme** `a[i]`: `Array<T, N>` ve `List<T>` için `Int` indeks; sınır dışı **panik** (derleme zamanında sabitse derleme hatası). `Map` indekslenmez (`get` kullanılır).
- **Dilimleme** `a[bas..<son]`: `List<T>` için yeni bir `List<T>` kopyası (S-38: dilim kopya mı görünüm mü, taslak kopya); `Array<T, N>` için dilim ifadesi yoktur (döngüyle kopyalanır). `String` dilimlemesi `s.slice(bas, son) -> StringView` ile yapılır (bayt konumları, karakter sınırı zorunlu).
- Açık uçlu `a[k..]` = `a[k..<a.len()]`.
- **Aralık ifadeleri** 4.13'tedir: `a..<b`, `a..=b`. Aralıklar `for` ve dilimlemede kullanılır; başka yerde bir değerdir (`let r = 0..<10`).

### 7.17 İfade türleri özeti

| İfade | Değeri | Not |
|---|---|---|
| Değişmez, ad | Kendi türü | 2.5, 5 |
| `( e )` | `e`'nin türü | Gruplama |
| `{ ... }` | Son ifadenin türü veya `()` | 7.14 |
| `if ... else ...` | Ortak dal türü | `else` yoksa `()` |
| `if let ...` | `()` | 7.10 |
| `match ... { ... }` | Ortak kol türü | Kapsayıcı olmalı |
| `while`, `for`, `loop` | `()` | `break` değer taşımaz |
| `return`, `break`, `continue` | `Never` | 7.15 |
| `f(...)`, `o.m()` | Dönüş türü | 6 |
| `a.b`, `a[i]`, `f()?` | Alan / öğe / iç tür | 7.2 |
| `\|x\| ...` | Anonim kapanış türü | 6.7 |
| `unsafe { ... }` | Blok değeri | 7.14 |
| `panic(...)`, `todo()`, `unreachable()` | `Never` | 11.7 |
| Atama `x = e` | `()` | Deyim |

---

<a id="bolum-8"></a>
## 8. Deyimler ve Denetim Akışı

### 8.1 Deyim nedir?

**Deyim (statement)**, bir blok `{ ... }` içinde satır sonlarıyla ayrılan bir birimdir. Cantle ifade odaklı olduğundan deyimler ile ifadeler arasındaki ayrım incedir: bir blok içindeki her öğe ya bir **bağlama deyimi** (`let`/`var`), ya bir **expect deyimi**, ya da bir **ifade**dir (deyim konumunda değeri atılır). Atama da bir ifadedir (türü `()`), deyim konumunda kullanılır.

Deyim türleri:

| Deyim | Biçim | Türü |
|---|---|---|
| Bağlama | `let desen [: Tür] = ifade`, `var desen [: Tür] = ifade` | — |
| İfade deyimi | `ifade` | `()` olmalı ya da değer `let _ =` ile atılmalı |
| Atama | `yer = ifade`, `yer op= ifade` | `()` |
| `expect` | `expect koşul [, mesaj]` | `()` (yalnızca `test`/`bench` gövdesinde) |
| Döngü | `while ...`, `for ...`, `loop ...` | `()` |
| Sıçrama | `return ...`, `break`, `continue` | `Never` |
| Blok | `{ ... }`, `unsafe { ... }`, `region ad { ... }` | Blok değeri (atılır) |

### 8.2 Bağlama deyimi

`let` ve `var` deyimleri 5. bölümde tanımlanmıştır. Burada yalnızca deyim olarak yerleri vurgulanır:

- Bir bağlama deyimi **blok içinde** (fonksiyon gövdesi, `if` dalı, döngü gövdesi, `unsafe` bloğu, çıplak blok) geçer; **modül düzeyinde** geçmez (modül düzeyinde `const`, `fn`, `struct`, `enum`, `interface`, `impl`, `type`, `mod`, `use`, `test`, `bench`, `extern` bulunur).
- Desen soldaki taraf olabilir: `let (x, y) = nokta`, `let Some(v) = ...` yazılamaz (yanlışlanabilir desen `let`'te yasaktır, `E04xx`; `if let` veya `match` kullanılır).
- Bağlama deyiminin değeri yoktur; ifade konumunda kullanılamaz (`let a = (let b = 1)` geçersizdir).

### 8.3 İfade deyimi ve değerin atılması

Bir blokta son olmayan bir ifade değer üretiyorsa bu değer **atılır**. 0.1'de bu durum uyarı verir (`W0xxx`: kullanılmayan değer) — özellikle `Option`/`Result` döndüren bir çağrının sonucunu yok saymak tehlikeli olabilir (11.9'daki `@must_use`).

```cnt
fn ornek() {
    hesapla()             // uyarı: kullanılmayan değer (Int döndürüyor)
    let _ = hesapla()     // uyarı yok: açıkça atıldı
    std.io.print("bitti") // () döndürür, uyarı yok
}
```

- `let _ = ifade` değeri açıkça atar; `_` joker desendir (9.6).
- Bir bloğun **son** ifadesi değeri blok değeri olur; atılmaz. Dönüş türü `()` olan fonksiyonda son ifadenin değeri `()` olmak zorundadır (6.3).

### 8.4 Atama deyimi

Atama ve bileşik atamalar birer ifadedir ama deyim olarak kullanılır (7.7). Sol taraf değiştirilebilir bir yer ifadesidir: `var` değişken, alan, indeks, deref (unsafe). `let` bağlamasına atama `E03xx` hatasıdır.

### 8.5 `expect` deyimi

`expect`, bir koşulun doğru olduğunu **test ve benchmark gövdesinde** bildirir (plan §5.6, §15):

```cnt
test "nokta toplamı" {
    let p = Nokta(x: 1.0, y: 2.0)
    expect p.x + p.y == 3.0
}

test "ayrıştırma hataları" {
    expect "abc".parse_int().is_none(), "abc sayı değildir"
}
```

- Biçim: `expect koşul` veya `expect koşul, mesaj` (ikinci ifade, `StringView`'e dönüşen bir metin; taslak). Koşul `false` ise test **başarısız** olur ve mesaj (varsa) raporlanır.
- `expect` yalnızca `test` ve `bench` gövdelerinde kullanılabilir; başka yerde `E00xx`/`E03xx` hatasıdır. Çalışma zamanı kodunda koşul denetimi için `assert(koşul)` çekirdek fonksiyonu kullanılır (11.7).
- `expect` bir **deyimdir**, ifade değildir; değeri yoktur.
- `assert` ile `expect` arasındaki ayrım (üretim derlemesinde `assert`'in kaldırılıp kaldırılmayacağı) Açık soru S-40'tadır; 0.1 taslağında `assert` her iki kipte de denetler ve başarısızlıkta panikler.

### 8.6 Döngü deyimleri

`while`, `for` ve `loop` ifadeleri deyim olarak kullanıldığında türleri `()`'tir (7.13). Döngü gövdesi bir bloktur; `break`/`continue` ile akış denetlenir. Döngü değeri 0.1'de yoktur (`break değer` yok).

### 8.7 Sıçrama deyimleri

`return`, `break`, `continue` (7.15). Hepsi `Never` türündedir; bloklarında son ifade olarak kalabilirler. `break`/`continue` döngü dışında, `return` fonksiyon/kapanış dışında `E03xx` hatasıdır.

### 8.8 Blok deyimleri

- **Çıplak blok** `{ ... }`: yeni kapsam; içindeki bağlamalar blok sonunda yıkılır (5.5).
- **`unsafe { ... }`**: güvenli olmayan işlemler (12.16).
- **`region ad { ... }`** (0.2): bölge tahsisi (12.14).
- Blok deyiminin değeri atılır; değeri kullanmak için `let x = { ... }` ifade konumunda yazılır.

### 8.9 `if` ve `match` deyim olarak

`if`/`match` değer üretiyorsa ve deyim konumundaysa değeri atılır; bu, "değeri yok sayılan ifade" uyarısına yol açar. Değeri olmayan `if` (tüm dallar `()`) ve `match` kolları `()` olan ifadeler uyarı üretmez.

```cnt
if hata_var {
    std.io.print("hata")
}                      // () — uyarı yok

match kod {
    0 => std.io.print("sıfır"),
    _ => std.io.print("başka"),
}                      // () — uyarı yok
```

### 8.10 Deyim listesi kuralları ve özet

1. Deyimler bir blokta **satır sonuyla** ayrılır; noktalı virgül yoktur (2.7). Aynı satırda iki deyim yazılamaz.
2. Bir deyim birden çok satıra yayılabilir: parantez içi ve süreklilik belirteçlerinden sonraki satır sonları bastırılır (2.7).
3. Bloğun son deyimi bir ifadeyse blok değeri odur; bağlama, `expect` veya döngü son deyimse blok değeri `()`'tir.
4. `let`/`var` ile bağlanan desen **yanlışlanamaz** olmalıdır (`let (a, b) = ...` geçerli; `let Some(a) = ...` geçersiz).
5. Deyim konumundaki değer üreten ifadeler uyarı verir; `let _ =` ile susturulur.
6. `unsafe` bloğu güvenli koddan yalnızca açıkça yazılarak girilir; `unsafe fn` çağırmak da `unsafe` bloğu gerektirir (12.16).

---

<a id="bolum-9"></a>
## 9. Yapılar, Enumlar, Desen Eşleme ve `@derive`

### 9.1 `struct` tanımı

```cnt
pub struct Nokta {
    pub x: Float,
    pub y: Float,
}

struct Tampon {
    veri: List<u8>,
    konum: Int = 0,          // alan varsayılan değeri (9.2)
}
```

- Biçim: `[pub] struct Ad [<GenerikParametreler>] { alan: Tür, ... }`. Alanlar virgülle ayrılır; son alandan sonra virgül **konabilir**. Virgül **zorunludur** (Taslak karar (T-51)): satır sonu alanları ayırmaz, `x: Float` ve `y: Float` satırları arasında virgül yoksa hata verilir. Bu, alan listesini bağımsız satırlarda güvenle düzenlemeyi sağlar.
- Alan görünürlüğü: `pub x: Float` alan dışarıdan erişilebilir; `x: Float` yalnızca modül içinde erişilebilir. `pub struct` olsa bile alanlar ayrıca `pub` yazılmadıkça kapalıdır.
- Alan türü `Sized` olmak zorundadır (tüm 0.1 türleri öyledir; `any` değildir).
- Yapılar **nominal**dir: aynı alanlara sahip iki yapı farklı türdür.
- Alan sırası, bellek düzeni sözleşmesi (`@repr(c)`) dışında uygulamaya bırakılmıştır; derleyici alanları yeniden sıralayabilir (12. bölüm).
- Özyinelemeli yapı doğrudan olamaz (sonsuz boyut); kendine referans için `Box<Düğüm>` veya `Option<Box<Düğüm>>` kullanılır (12.13).
- Boş yapı (`struct Birim {}`) geçerlidir ve tek değerlidir (`Birim {}`).
- Alan adları aynı yapıda benzersiz olmak zorundadır; tür parametreleriyle aynı adı taşıyamaz.

### 9.2 Alan varsayılan değerleri

Bir alan `= ifade` ile varsayılan değer alabilir: `konum: Int = 0`. Varsayılan değer, alan oluşturma sırasında **atlandığında** değerlendirilir (Taslak karar (T-52)); değer verilirse varsayılan hiç değerlendirilmez.

- Varsayılan ifade, alan türüne sahip olmalı ve yapı oluşturma anında değerlendirilebilir olmalıdır (diğer alanlara erişemez; `self` yoktur).
- Varsayılan değerler `pub` alanlarda da geçerlidir ve API'nin bir parçasıdır.
- Tüm alanları varsayılan olan bir yapı `Tampon {}` ile (hiç alan vermeden) oluşturulabilir.

### 9.3 Yapı oluşturma biçimleri

0.1'de bir yapı **iki biçimde** oluşturulabilir (Taslak karar (T-53); Açık soru S-03):

**1. Süslü parantezli biçim (kanonik):**

```cnt
let p = Nokta { x: 1.0, y: 2.0 }
let t = Tampon { veri: [1u8, 2u8] }              // konum varsayılan 0
let k = Nokta { x, y }                            // alan kısaltması: x: x, y: y
let g = Nokta { x: 3.0, ..p }                     // yapı güncelleme: p'nin kalan alanları
```

- Alan adları yazılır; **alan kısaltması** (`Nokta { x, y }`) aynı adlı değişkeni alana verir.
- **Yapı güncelleme** (`..p`): belirtilmeyen alanlar `p`'den kopyalanır/taşınır. `..p` sonda olmalıdır; `p` sahipli bir türse ve kopyalanan alanlar taşınıyorsa `p` kısmen taşınmış olur.
- Tüm alanlar verilmeli veya varsayılanı olmalıdır; eksik alan `E02xx` hatasıdır.
- Koşul bağlamında süslü biçim `{` blok ile karıştığı için parantez gerekir (3.3 kural 1).

**2. Parantezli biçim (adlandırılmış argümanlı çağrı):**

```cnt
let p = Nokta(x: 1.0, y: 2.0)
```

- Plan örneklerinde kullanılan bu biçim, yapı adının adlandırılmış argümanlı bir çağrısı gibi ayrıştırılır; argümanlar **adlandırılmış olmak zorundadır** ve tüm alanlar (varsayılanı olanlar hariç) verilmelidir.
- Parantezli biçimde alan kısaltması ve `..` güncellemesi **yoktur**.
- İki biçim aynı değeri üretir; biçimlendirici ve `cantle doc` kanonik süslü biçimi kullanır (önerilir: yeni kodda süslü biçim).

### 9.4 `enum` tanımları

```cnt
pub enum Durum {
    Baslangic,
    Calisiyor(Int),                       // konumsal alan
    Hata { kod: Int, mesaj: String },     // adlandırılmış alanlar
    Beklemede,                            // birim varyant
}

enum Option<T> {
    Some(T),
    None,
}
```

- Varyantlar üç türlüdür: **birim** (`Baslangic`), **konumsal** (`Calisiyor(Int)`, birden çok alan olabilir: `Cift(Int, Int)`), **adlandırılmış** (`Hata { kod: Int, mesaj: String }`). Konumsal ve adlandırılmış alanlar aynı varyantta karışamaz (Taslak karar (T-55): varyant alanları ya tümü konumsal ya tümü adlandırılmıştır).
- Varyantlar virgülle ayrılır (son virgül serbest). Enum'un ayırıcı (discriminant) değeri yoktur; `enum` tamsayıya dönüştürülmez (0.1).
- Varyant oluşturma: `Durum::Calisiyor(50)`, `Durum::Hata { kod: 404, mesaj: "yok" }`, `Durum::Baslangic`.
- Varyant alanlarına erişim `match` ile yapılır; doğrudan `.alan` erişimi yoktur.
- Enum'lar generik olabilir (`Option<T>`, `Result<T, E>`).
- Bir enum'ın tüm varyantları aynı modülde ve aynı enum tanımında olmak zorundadır (enumlar açık kümelerdir; genişletilemez).
- Bellek: bir enum değeri, en büyük varyantının boyutu + ayırıcı etiket kadar yer kaplar. `Option<Box<T>>` gibi durumlarda etiket işaretçinin boş değeriyle sıkıştırılabilir (uygulamaya bırakılmıştır).

### 9.5 `impl` blokları

```cnt
impl Nokta {
    fn sifir() -> Nokta { Nokta { x: 0.0, y: 0.0 } }        // ilişkili fonksiyon

    fn uzunluk(self) -> Float {                              // metot
        (self.x * self.x + self.y * self.y).sqrt()
    }

    fn tasi(inout self, dx: Float, dy: Float) {             // değiştiren metot
        self.x += dx
        self.y += dy
    }
}
```

- `impl Tür { ... }` bloğu yalnızca **fonksiyonlar** (metotlar ve ilişkili fonksiyonlar) içerir; sabit içeremez (Taslak karar (T-54): ilişkili sabit yoktur, `const` modül düzeyindedir). İlişkili sabit ihtiyacı Açık soru S-21 ile birlikte değerlendirilecektir.
- Aynı tür için birden çok `impl` bloğu yazılabilir; hepsi türün tanımlandığı **modülde** olmak zorundadır (T-37). Boş `impl` bloğu geçerlidir (varsayılan metotları olan arayüzler için, T-59).
- Generik türler için `impl<T> Kutu<T> { ... }`; sınırlı uygulamalar için `impl<T: Ord> ...` (sınır sözdizimi taslak; 10.6).
- Metot adları aynı tür için benzersizdir; arayüzden gelen metotlarla aynı adı taşıyan içsel metot çakışma hatasıdır (`E02xx`).
- `impl Arayüz for Tür { ... }` biçimi arayüz uygulamasıdır (10.6).

### 9.6 Desenler

Desenler `match`, `if let`, `let` (yalnızca yanlışlanamaz desenler), `for` ve fonksiyon parametrelerinde kullanılır.

| Desen | Örnek | Anlamı |
|---|---|---|
| Joker | `_` | Her değer; bağlama yapmaz |
| Değişken | `x` | Her değeri bağlar |
| Değişmez | `0`, `"abc"`, `true`, `'a'` | Eşitlik |
| Negatif tamsayı | `-1` | Değer `-1` |
| Demet | `(a, b)`, `(0, x)` | Öğe öğe |
| Yapı | `Nokta { x, y }`, `Nokta { x, .. }` | Alan adıyla; `..` kalan alanları yok sayar (T-56: `..` yoksa tüm alanlar yazılır) |
| Enum varyantı | `Some(x)`, `Durum::Hata { kod, .. }`, `Durum::Baslangic` | Varyant ve alanları |
| Dizi | `[a, b, c]`, `[..]` | Tam uzunluk veya herhangi bir uzunluk (0.1'de `[ilk, ..]` gibi kısmi desen yok — S-15) |
| Veya | `1 \| 2 \| 3`, `Durum::Baslangic \| Durum::Beklemede` | Seçeneklerden biri |
| Aralık | `0..=9`, `'a'..='z'` | Sınırlar dâhil/hariç (taslak; S-15) |
| Bağlama | `x @ 1..=5` | Eşleşen değeri `x`'e bağlar (taslak; S-15) |

Kurallar:

- **Yanlışlanabilirlik:** `let` ve `for` desenleri her değerle eşleşmek zorundadır (yanlışlanamaz): `let (a, b) = ...` geçerli, `let Some(a) = ...` geçersizdir (`E04xx`). `if let` ve `match` yanlışlanabilir desen kabul eder.
- **Sahiplik (T-48):** `match` edilen değer bir **sahiplik** değeriyse (bir değişken), bağlayan desenler (`x`, `Some(x)`, `Nokta { x, .. }`) değerin alanlarını **taşır**; değer bir **ödünç**se (parametre), bağlamalar ödünç olur. Taşınan değer sonradan kullanılamaz.
- Veya desenlerinde tüm alternatifler **aynı bağlamaları** aynı türle yapmalıdır.
- Aralık desenleri yalnızca tamsayı ve `Char` değişmezlerinde geçerlidir; kayan nokta aralığı yoktur.
- `&desen` (ödünç deseni) 0.1 dilbilgisinde **yoktur** (S-15); ödünç bir değeri eşlerken desen doğrudan yazılır.
- Desenler iç içe geçebilir: `Some(Nokta { x: 0.0, .. })`, `(Some(a), [b, _])`.
- `match` kapsayıcılığı derleyici tarafından denetlenir (7.12); enum desenlerinde tüm varyantlar, tamsayılarda aralıkların kapsayıp kapsamadığı (0.1'de yalnızca joker ile kapsayıcılık garantili — tam aralık analizi taslak).

### 9.7 `@derive`

`@derive(...)` özniteliği, yapı ve enumlarda standart arayüzlerin uygulamalarını **otomatik üretir** (plan §5.5, §7.6):

```cnt
@derive(Eq, Ord, Hash, Clone, Show)
pub struct Nokta {
    pub x: Float,       // HATA: Float Eq/Ord uygulamaz → derive derlenmez (T-15)
    pub y: Float,
}

@derive(Eq, Ord, Hash, Clone, Show)
pub enum Renk {
    Kirmizi,
    Yesil,
    Mavi,
}
```

| Arayüz | Türetilebilir | Türetme kuralı |
|---|---|---|
| `Eq` | Evet | Tüm alanlar/varyant alanları `Eq` olmalı; alanlar sırayla karşılaştırılır |
| `Ord` | Evet | Alanlar sırayla; enumlarda önce **varyant sırası**, sonra alanlar |
| `Hash` | Evet | Alanlar sırayla hash'lenir; `Eq` ile tutarlı |
| `Clone` | Evet | Tüm alanlar `Clone` olmalı; alanlar kopyalanır (derin) |
| `Default` | Evet | Tüm alanlar `Default` olmalı veya alan varsayılanı olmalı; enumlarda **yalnızca tek varyantlı** enum türetebilir (o varyant birimse) |
| `Show` | Evet | `Ad { x: 1.0, y: 2.0 }` biçiminde yazdırır (`{x}` enterpolasyonuyla) |
| `Format` | Hayır | Elle uygulanır |
| `Drop` | Hayır | Elle uygulanır (12.15) |

Kurallar:

- Derive, alan türlerinin ilgili arayüzü uygulamasını **gerektirir**; uygulamıyorsa hata `E02xx` ile alanın türünü gösterir. `Float` alanlı bir yapıya `@derive(Eq)` yazılamaz (T-15) — kıyaslama için `Ord` yerine elle bir metot yazılır.
- Türetilen uygulama, `impl` bloğu ile aynı görünürlüktedir ve `cantle doc` belgesinde **görünür** (T-57: türetilen metotlar belgeye yazılır).
- Aynı arayüz hem `@derive` hem elle `impl` ile uygulanamaz (çakışma hatası `E02xx`).
- `@derive` birden çok kez yazılabilir; birleştirilir. Bilinmeyen arayüz adı `E01xx`/`E02xx` hatasıdır.
- Türetilen `Show` biçimi kararlıdır (API'nin parçası sayılır): `Ad { alan: deger, ... }`. Kullanıcıya gösterilen metin için elle `Show` yazmak (önerilir) daha temiz çıktı verir.

### 9.8 `@repr(c)` ve bellek düzeni

`@repr(c)` özniteliği bir yapının alanlarını C ABI'sine uygun biçimde düzenler: alanlar **bildirim sırasıyla**, C hizalama kurallarıyla yerleştirilir; araya dolgu (padding) eklenebilir.

```cnt
@repr(c)
pub struct Kayit {
    pub kimlik: UInt32,
    pub boyut: UInt32,
    pub ad: *u8,        // ham işaretçi (unsafe alanlar yalnızca FFI yapılarında)
}
```

- `@repr(c)` yalnızca **yapılar** içindir; enumlarda kullanımı 0.1'de desteklenmez (Açık soru S-28; 0.3'te değerlendirilecek).
- `@repr(c)` yapılarının alanları yalnızca C'de karşılığı olan türler olabilir: tamsayılar, `Float`/`Float32`, `Bool` (1 bayt, C `_Bool`), ham işaretçiler, iç içe `@repr(c)` yapıları ve `Array<T, N>`.
- `@repr(c)` olmayan yapıların düzeni **uygulamaya bırakılmıştır**; `extern "c"` fonksiyonlarına doğrudan geçirilemez (derleme hatası).
- `@repr(c)` yapılarının boyutu `std.mem.size_of<T>() -> Int` ile alınabilir (0.1 çekirdek).

### 9.9 Const generikler ve `Nat`

`Nat`, negatif olmayan tamsayı **const generik** parametrelerinin türüdür; yalnızca tür parametresi konumunda kullanılır:

```cnt
struct Sablon<const N: Nat> {
    veri: Array<u8, N>,
}

fn sifirla<const N: Nat>(inout d: Array<u8, N>) {
    var i = 0
    while i < N {
        d[i] = 0
        i += 1
    }
}

fn ornek() -> Array<u8, 4> {
    var d: Array<u8, 4> = [1, 2, 3, 4]
    sifirla(&d)
    d
}
```

- `N` gövde içinde bir tamsayı sabiti gibi kullanılabilir (karşılaştırma, aritmetik, `Array` boyutu).
- Tür argümanı olarak verilen değer bir **sabit ifade** olmak zorundadır (`Sablon<8>`, `Array<Int, 2 + 2>`).
- `Nat`'ın en büyük değeri platforma bağlı değildir; `Array` boyutları `Int` aralığındadır (Taslak).
- `Nat` yalnızca const generik parametresi konumunda geçerlidir; normal değişken türü olarak kullanılamaz (`let n: Nat = 3` geçersizdir).

### 9.10 Sık hatalar

| Hata | Tanı | Çözüm |
|---|---|---|
| Alanlar arasında virgül eksik | `E00xx`/`E02xx`: beklenen `,` | Virgül koyun (T-51) |
| `Nokta(x: 1.0, y: 2.0)` yerine `Nokta(1.0, 2.0)` | `E02xx`: adlandırılmış argüman bekleniyor | Alan adlarını yazın |
| `@derive(Eq)` `Float` alanlı yapıda | `E02xx`: `Float` `Eq` uygulamaz | Elle `eq` metodu yazın |
| Enum varyantına `.` ile erişim | `E02xx`: böyle bir alan yok | `::` kullanın (`Durum::Baslangic`) |
| `let Some(x) = o` | `E04xx`: yanlışlanabilir desen | `if let` / `match` |
| Özyinelemeli yapı doğrudan | `E02xx`: sonsuz boyut | `Box<...>` kullanın |

---

<a id="bolum-10"></a>
## 10. Arayüzler, Generikler, Kısıtlar ve Statik Dağıtım

### 10.1 Arayüz (`interface`) tanımı

```ebnf
interface_item   = [ "pub" ] "interface" IDENT [ generic_params ]
                   [ ":" bounds ] "{" nls { interface_member nls } "}" ;
interface_member = { attribute nls } ( interface_fn | associated_type ) ;
interface_fn     = [ "async" ] "fn" IDENT [ generic_params ]
                   "(" [ params ] ")" [ "->" return_type ] [ effect_clause ]
                   [ block ] ;
```

- Arayüz, bir türün uygulamak zorunda olduğu **metot imzalarını** (ve [0.3] ilişkili türleri) listeler.
- Metot imzası gövdesiz yazılır (`fn alan(self) -> Float`); gövde **varsayılan metot** tanımlar (10.2).
- Arayüz adları `CamelCase`'tir; arayüzler `pub` ile dışa açılır.
- Bir arayüz başka bir arayüzü **kısıt** olarak genişletebilir: `interface Sekil : Alan + Show { ... }` — `Sekil` uygulayan tür `Alan` ve `Show`'u da uygulamak zorundadır (dilbilgide `[ ":" bounds ]`).
- Arayüzler 0.1'de **statik dağıtım** için kullanılır: generik kısıt olarak (`<T: Alan>`) veya `impl Arayüz` parametresi olarak [0.3]. Dinamik dağıtım `any Arayüz` [0.2] ile gelir (10.9).
- Arayüzlerin kendi gövdeleri yoktur; yalnızca imza listesi ve varsayılan metotlar vardır.
- Arayüz içindeki metotlar `pub` yazılmaz (arayüzün görünürlüğü üyelerini kapsar).

```cnt
interface Alan {
    fn alan(self) -> Float
    fn ad(self) -> String { "şekil" }
}
```

### 10.2 Varsayılan metotlar

- Gövdeli yazılan arayüz metodu **varsayılan uygulamadır**; uygulayan tür bu metodu yazmazsa varsayılan kullanılır.
- Varsayılan metot, arayüzün diğer metotlarını çağırabilir (`self.alan()`).
- Varsayılan metot, uygulayan türün alanlarına erişemez (yalnızca arayüz sözleşmesini bilir).
- Uygulayan tür, varsayılanı **geçersiz kılabilir** (kendi `impl` bloğunda aynı imzayı yazar).
- Varsayılan metodu olan bir arayüz, bir türe `impl Arayüz for Tür { }` (boş gövde) ile uygulanabilir — tüm metotlar varsayılan ya da ilişkili tür atanmışsa (Taslak karar (T-59)).

### 10.3 Tür takma adları ve ilişkili türler

- **Takma ad:** `type Metin = String` — yeni tür değil, eşanlamlı ad (4.16). Kapsamı S-13'tür.
- **İlişkili tür [0.3]:** `interface Iterator { type Item  fn next(inout self) -> Option<Item> }`. Uygulama `type Item = Int` ile yapılır. 0.1'de yoktur (4.19, T-25).

### 10.4 Arayüz uygulama (`impl Arayüz for Tür`)

```ebnf
impl_item   = "impl" [ generic_params ] type [ "for" type ]
              "{" nls { impl_member nls } "}" ;
impl_member = { attribute nls } fn_item ;
```

Kurallar:

1. `impl Alan for Daire { ... }` — `Daire` türünün `Alan` arayüzünü uyguladığını bildirir.
2. `impl` bloğu, arayüzün gövdesiz **tüm** metotlarını (ve [0.3] ilişkili türleri) içermek zorundadır; eksik metot derleme hatasıdır (`E09xx`). Varsayılan metotlar yazılmayabilir.
3. Metot imzaları arayüzdeki imzayla **birebir uyumlu** olmalıdır (parametre türleri, modlar, dönüş türü, efekt).
4. Bir tür aynı arayüzü **iki kez** uygulayamaz; iki farklı arayüzü uygulayabilir.
5. `impl` bloğu yalnızca fonksiyon içerir; arayüz uygulamasına ek yardımcı fonksiyonlar içsel `impl Tür { ... }` bloğuna yazılır.
6. `self` alıcısı, arayüz imzasındaki alıcıyla aynı modda olmalıdır (`self` → `self`, `inout self` → `inout self`).
7. **Boş uygulama (marker arayüz):** `interface Send {}` gibi gövdesiz arayüzler işaret arayüzüdür; `impl Send for Tür {}` ile uygulanır (0.3'te anlam kazanır, 12.18).

```cnt
struct Daire { r: Float }
struct Dikdortgen { w: Float, h: Float }

impl Alan for Daire {
    fn alan(self) -> Float { 3.14159 * self.r * self.r }
    fn ad(self) -> String { "daire" }
}

impl Alan for Dikdortgen {
    fn alan(self) -> Float { self.w * self.h }
}

fn toplam_alan<T: Alan>(seyler: List<T>) -> Float {
    var toplam = 0.0
    for s in seyler { toplam += s.alan() }
    toplam
}
```

### 10.5 Coherence (yetim) kuralı

Plan §5.5: **"`impl` ya türün ya da arayüzün sahibi olan pakette yazılabilir."**

1. Bir paket, **kendi türü** için herhangi bir arayüzü uygulayabilir (`impl Alan for Daire` — `Daire` bu paketteyse).
2. Bir paket, **kendi arayüzünü** herhangi bir türe uygulayabilir (`impl BenimArayuzum for Int`).
3. Bir paket, ne türün ne arayüzün sahibi değilse `impl` yazamaz (yetim kuralı ihlali, `E09xx`).
4. Aynı `(tür, arayüz)` çifti için iki farklı `impl` yazılamaz (çakışma hatası, `E09xx`).
5. **Uzantı metotları** (yabancı türe yabancı arayüzle metot eklemek) 0.2'de, aynı kuralla gelir (plan §5.5).
6. Coherence, generik türlerde de geçerlidir: `impl<T> Alan for List<T>` yalnızca `List` veya `Alan` bu paketteyse yazılabilir.

### 10.6 Generik parametreler, kısıtlar ve monomorfizasyon

- **Generik parametre:** `<T>`, `<T: Kısıt>`, `<T: A + B>`, `<const N: Nat>`, `<T, U>`.
- **Kısıt (bound):** Bir generik parametrenin uygulamak zorunda olduğu arayüzler. Kısıtsız `T` yalnızca taşıma/kopyalama dışında hiçbir işlem yapamaz (karşılaştırma, biçimlendirme, alan erişimi yok).
- **Monomorfizasyon:** Generik bir fonksiyon her somut tür argümanı için ayrı bir kopya olarak derlenir; `toplam_alan<Daire>` ve `toplam_alan<Dikdortgen>` iki ayrı fonksiyondur. Sonuç: sıfır maliyetli, satır içine alınabilir, sanal tablo yok (plan §5.5).
- **Statik dağıtım (0.1):** Arayüz çağrıları derleme zamanında çözülür; `s.alan()` çağrısı doğrudan `Daire`'nin `alan` fonksiyonuna gider.
- **İkili boyutu:** Monomorfizasyon kod boyutunu büyütebilir; derleyici aynı somutlaşmaları paylaştırır (plan §7.2).
- **Generik parametrelerde tür çıkarımı:** Çağrı yerinde tür argümanları çıkarılır (`toplam_alan(seyler)`); belirsizse açıkça yazılır (`f::<Int>(x)` veya `f<Int>(x)` — taslak, T-60: tür argümanları ifade içinde `::<>` ile yazılır).
- **Kısıtlar nerede yazılır:** `<...>` içinde. `where` cümlesi **taslakta yoktur** (S-13).

```cnt
fn en_buyuk<T: Ord>(a: T, b: T) -> T {
    if a.cmp(b) >= 0 { a } else { b }
}

fn yazdir<T: Show>(x: T) { std.io.print("{x}") }

fn ornek() -> Int {
    let m = en_buyuk(3, 7)
    yazdir(m)
    m
}
```

### 10.7 Standart arayüzler

| Arayüz | Anlamı | Metotlar (taslak) | Not |
|---|---|---|---|
| `Eq` | Tam eşitlik | `eq(self, diger: Self) -> Bool` | `Float` uygulamaz |
| `Ord` | Toplam sıra | `cmp(self, diger: Self) -> Int` (veya `Ordering`) | `Eq` gerektirir |
| `Hash` | Hash değeri | `hash(self) -> UInt64` | `Eq` gerektirir |
| `Show` | İnsan-okur gösterim | `show(self) -> String` | `@derive(Show)` |
| `Format` | Biçimlendirme | `format(self, belirteç)` | `"{x:>8.2}"` için |
| `Clone` | Derin kopya | `clone(self) -> Self` | `@derive(Clone)` |
| `Default` | Varsayılan değer | `default() -> Self` | `@derive(Default)` |
| `Num` | Sayısal işlemler | `+`, `-`, `*`, `/` | İlkel sayılar için |
| `Iterable` | Yinelebilirlik | `iter(self)` | `for` döngüsünün temeli |
| `Iterator<T>` | Yineleyici (0.1: somut) | `next(inout self) -> Option<T>` | 0.3'te `Iterator` + ilişkili `Item` türü (4.19) |
| `Drop` | Yıkıcı | `drop(inout self)` | 12.15 |
| `From` | Dönüşüm | `from(deger: T) -> Self` | 7.9 |
| `Error` | Hata | `message(self) -> String` | 11.6 |
| `Send` [0.3] | Görevler arası taşınabilir | — (işaret) | 12.18 |
| `Sync` [0.3] | Paylaşımlı erişime güvenli | — (işaret) | 12.18 |

Notlar:

- `Num`, `Ord`, `Eq`, `Hash`, `Show`, `Default`, `Iterable`, `Send`, `Sync` plan §7.2'de sayılan standart kısıtlardır; `Clone`, `Drop`, `Format`, `From`, `Error` plan §15.1–§15.2'de geçer. Tablodaki metot adları **taslaktır** (S-42: standart arayüz metot imzaları).
- `Show` ve `Format` ayrımı: `Show` insan-okur (`"42"`), `Format` biçim belirteçli (`"{x:>8.2}"`). Enterpolasyon ikisini de kullanabilir (7.11).
- `Send`/`Sync` 0.1'de tanımlı değildir; 0.3'te gelir.

### 10.8 Const generics

- `Array<T, N>`, `Tensor<Float32, [M, K]>`, `Matrix<Float32, M, N>` boyutları derleme zamanı sabitleridir.
- Const generik parametre: `fn matmul_add<const M: Nat, const K: Nat, const N: Nat>(...)` (plan §9.5).
- Const argümanlar: tamsayı değişmezi, `const` sabiti, const generik parametre veya `const` ifade (S-21).
- `Nat` = negatif olmayan tamsayı sabit türü (derleme zamanı).
- Biçim bağlamında `[M, K]` bir const argüman listesidir (dilbilgide `shape_arg`).

### 10.9 Dinamik dağıtım: `any Arayüz` [0.2] ve `impl Arayüz` [0.3]

- **`any Alan` [0.2]:** Tür silme ile dinamik dağıtım; değer bir vtable + veri işaretçisi olarak taşınır. `let sekiller: List<any Alan> = [Daire(1.0), Dikdortgen(2.0, 3.0)]` (taslak). Dinamik dağıtım **açıkça** yazılır; varsayılan değildir.
- **`impl Alan` parametresi [0.3]:** `fn yazdir(s: impl Alan)` — çağıran türü belirtmeden arayüz kısıtı; `fn yazdir<T: Alan>(s: T)` ile aynıdır (sözdizimi kısayolu).
- 0.1'de ikisi de yoktur; `any` rezerve sözcüktür (2.4).

### 10.10 Kısıt çözümü ve tanılar

- Derleyici, generik bir fonksiyonun gövdesini **kısıtlara göre** denetler: `<T: Alan>` içinde `T` üzerinde yalnızca `Alan` metotları çağrılabilir.
- Kısıt sağlanmıyorsa tanı `E09xx` veya `E02xx` aralığındadır: "`Dikdortgen` türü `Alan` arayüzünü uygulamıyor".
- Kısıt döngüsü (ör. `impl<T: A> A for List<T>` kendine başvurursa) derleme hatasıdır (`E09xx`).
- Eksik metot: "`impl Alan for Daire` bloğu `alan` metodunu içermiyor" (`E09xx`).
- Fazladan metot: "`impl Alan for Daire` içindeki `cevre` arayüzde tanımlı değil" (`E09xx`).
- İmza uyuşmazlığı: "`ad` metodunun dönüş türü `String` bekleniyordu, `Int` bulundu" (`E09xx`/`E02xx`).

### 10.11 Örnek: generik ve statik dağıtım

```cnt
interface Alan {
    fn alan(self) -> Float
    fn ad(self) -> String { "şekil" }
}

struct Daire { r: Float }
struct Dikdortgen { w: Float, h: Float }

impl Alan for Daire {
    fn alan(self) -> Float { 3.14159 * self.r * self.r }
    fn ad(self) -> String { "daire" }
}

impl Alan for Dikdortgen {
    fn alan(self) -> Float { self.w * self.h }
}

fn toplam_alan<T: Alan>(seyler: List<T>) -> Float {
    var toplam = 0.0
    for s in seyler { toplam += s.alan() }
    toplam
}

fn rapor<T: Alan + Show>(s: T) -> String {
    let a = s.alan()
    "{s}: {a}"
}

fn ornek() -> Float {
    let daireler = [Daire(r: 1.0), Daire(r: 2.0)]
    let t = toplam_alan(daireler)
    std.io.print(rapor(Daire(r: 3.0)))
    t
}
```

---

<a id="bolum-11"></a>
## 11. Hata Yönetimi

### 11.1 İlkeler

Cantle'de **istisna (exception) yoktur** ve **`null` güvenli kodda yoktur** (plan §7.4). Hata iki kümeye ayrılır:

| Küme | Temsil | Ne zaman | Nasıl ele alınır |
|---|---|---|---|
| **Beklenen hata** | `Result<T, E>`, `Option<T>` | Dosya yok, ayrıştırma başarısız, ağ kesildi, değer bulunamadı | Dönüş değeri olarak; `match`, `if let`, `?`, `.unwrap_or(...)` |
| **Programlama hatası (hata/panik)** | `panic(...)`, `assert(...)` | Dizin sınırı dışı, tamsayı taşması, imkânsız durum | Panik: süreç sonlanır (11.7) |

- **Hatalar değerdir:** `Result<T, E>` normal bir değerdir; saklanabilir, döndürülebilir, koleksiyonda tutulabilir, `?` ile yayılabilir.
- **Sessiz yutma yoktur:** `#[must_use]` (`@must_use`) işaretli `Result`/`Option` değerleri kullanılmazsa uyarı verilir (11.9).
- **Panik bir hata yönetim aracı değildir:** Panik, programın devam edemeyeceği iç tutarsızlıklar içindir. Kullanıcı girdisi, dosya sistemi, ağ gibi dış dünyadan gelen her başarısızlık `Result` ile döndürülür (önerilir; `panic` yalnızca belgelenmiş sözleşme ihlallerinde).
- **`main` dışında hiçbir yerde süreç sonlandırılmaz:** `std.process.exit(kod)` açık bir istisnadır (0.1'de `std.process` kapsamı taslaktır).

### 11.2 `Option` ve `Result` özeti

Bu türler 4.10'da ayrıntılıdır. Hata yönetimi açısından kullanım kalıpları:

```cnt
fn ayristir(metin: String) -> Result<Int, AyristirmaHatasi> {
    if metin.is_empty() {
        return Err(AyristirmaHatasi::Bos)
    }
    match metin.parse_int() {
        Some(n) => Ok(n),
        None => Err(AyristirmaHatasi::Gecersiz(metin)),
    }
}

fn guvenli(metin: String) -> Int {
    ayristir(metin).unwrap_or(0)          // hatayı yut, varsayılan kullan
}

fn zorunlu(metin: String) -> Int {
    match ayristir(metin) {
        Ok(n) => n,
        Err(_) => panic("girdi sayı olmalı"),   // hata varsa panik (mesajlı)
    }
}
```

| Kalıp | Yöntem | Ne zaman |
|---|---|---|
| Eşleme | `match`, `if let` | Hata türüne göre farklı davranış |
| Yayma | `?` | Hatayı çağırana devret |
| Varsayılan | `unwrap_or`, `unwrap_or_default` | Hata önemsiz |
| Panik | `unwrap`, `match` + `panic("...")` | Hata olmamalı (sözleşme); `expect` anahtar sözcük olduğu için metot değildir (11.2) |
| Dönüştürme | `ok()`, `err()`, `ok_or(e)` | `Option` ↔ `Result` |
| Eşleme | `map`, `map_err`, `and_then` | Değeri/hata türünü dönüştürmek |

### 11.3 `?` işleci kuralları

`?` (7.8), hata yaymanın birincil yoludur:

1. **Kapsayan fonksiyonun dönüş türü uygun olmalıdır:** `Option<T>` için `Option<U>`, `Result<T, E>` için `Result<U, E2>`.
2. **Hata dönüşümü `From` ile yapılır:** `Err(e)` (`e: E`) kapsayan fonksiyonun `Err` değerine `E2: From<E>` uygulanarak dönüştürülür (plan §15.2). Aynı tür için özdeş dönüşüm (`From<T> for T`) vardır; ayrıca `?` `From` uygulanmıyorsa derleme hatasıdır (`E09xx`: `From<...>` uygulanmıyor).
3. **`?` `Option` ile `Result` arasında dönüşüm yapmaz.** `Option`'dan `Result`'a geçmek için `.ok_or(hata)?` veya `.ok_or_else(|| hata)?` kullanılır.
4. **`?` bir `None` veya `Err` değerini taşır**; hata değerinin sahipliği kapsayan fonksiyona geçer.
5. **`?` `main`'de kullanılamaz** (0.1 taslağı; `main` `()` döndürür — S-22).
6. **`?` kapanış içinde** kullanılabilir; kapanışın dönüş türü uygun olmalıdır.

```cnt
enum UygulamaHatasi {
    Dosya(DosyaHatasi),
    Ayristirma(AyristirmaHatasi),
}

impl From<DosyaHatasi> for UygulamaHatasi {
    fn from(e: DosyaHatasi) -> UygulamaHatasi { UygulamaHatasi::Dosya(e) }
}

impl From<AyristirmaHatasi> for UygulamaHatasi {
    fn from(e: AyristirmaHatasi) -> UygulamaHatasi { UygulamaHatasi::Ayristirma(e) }
}

fn yapilandirma_oku(yol: String) -> Result<Int, UygulamaHatasi> {
    let metin = std.fs.read_string(yol)?      // DosyaHatasi → UygulamaHatasi (From)
    let deger = ayristir(metin)?               // AyristirmaHatasi → UygulamaHatasi (From)
    Ok(deger)
}
```

### 11.4 Hata türü tasarımı

- **Kütüphaneler `enum` hata türleri tanımlar:** `enum DosyaHatasi { Bulunamadi(String), IzinYok(String), Io(IoHatasi) }`. Varyantlar `match` ile ayrıntılı ele alınabilir; `Show` ve `Error` uygular.
- **Uygulamalar** tek bir `UygulamaHatasi` enum'unda toplar ve alt hataları `From` ile dönüştürür (11.3 örneği).
- **Hata türü `Sized` olmalıdır**; `any Error` 0.2'ye kadar yoktur (10.9).
- **Hata türü `Show` uygulamalıdır** (kullanıcıya gösterilebilir mesaj); `Error` arayüzü (11.6) bunu genişletir.
- **Hata türü `Clone` uygulamak zorunda değildir**; hata değerinin sahipliği devredilir (taşınır).
- **`panic` mesajları ile `Result` hata değerleri karıştırılmaz:** `Result` hata türü bir *değerdir* (alanları, varyantları vardır); panik mesajı bir *metindir*.
- `From` uygulaması **yan etkisiz** olmalıdır (önerilir); `From` hata dönüştürme dışında da kullanılabilir (7.9).

### 11.5 `.context(...)` ile bağlam ekleme

Plan §15.2: "bağlam ekleme (`.context(\"dosya okunamadı\")`)". Bir `Result<T, E>` değerine insan-okur bağlam ekleyen metot:

```cnt
let icerik = std.fs.read_string(yol).context("ayarlar dosyası okunamadı")?
```

- `.context(mesaj: StringView) -> Result<T, BaglamliHata<E>>` (taslak ad; S-42): hata varsa `E` değerini ve mesajı taşıyan bir `BaglamliHata<E>` üretir; `Ok` değeri değişmez.
- `BaglamliHata<E>`, `Error` arayüzünü uygular ve `message()` içinde bağlam zincirini yazar: `"ayarlar dosyası okunamadı: dosya bulunamadı"`.
- `.context(...)` bir `?` ile birlikte kullanılır; `?`'dan önce çağrılır. `.with_context(|| "...")` (tembel mesaj) taslakta yoktur; mesaj her zaman değerlendirilir (ucuz bir metin değişmezi olması beklenir).
- `Option<T>` için `.context(...)` yoktur; `Option`'dan bağlamlı hataya geçmek için `.ok_or(hata)` kullanılır.

### 11.6 `Error` arayüzü

```cnt
interface Error {
    fn message(self) -> String
}
```

- `Error`, `Show`'u genişletir (10.1): `interface Error : Show { fn message(self) -> String }` — bir hata hem `Show` hem `message()` sunar.
- `message()` kullanıcıya gösterilecek, **kısa ve eyleme dönük** bir metin döndürür (önerilir).
- `Error` 0.1'de **statik** kullanılır: `fn f<E: Error>(...)`; `any Error` 0.2'de gelir (10.9).
- `Error` arayüzü hata *türü* değil, hata *davranışı*dır; `Result<T, E>`'de `E` herhangi bir tür olabilir, `E: Error` şartı yalnızca hata raporlamak için gerekir (önerilir: kütüphane hata türleri `Error` uygular).

### 11.7 `panic`, `assert`, `todo`, `unreachable`

| Ad | Biçim | Anlamı |
|---|---|---|
| `panic` | `panic(mesaj: StringView) -> Never` | Programı durdurur; mesajı ve konumu yazar |
| `assert` | `assert(kosul: Bool) -> ()` | Koşul `false` ise `panic` (çekirdek fonksiyon) |
| `todo` | `todo() -> Never` | Henüz yazılmamış gövde; `panic("henüz yazılmadı")` eşdeğeri (T-50) |
| `unreachable` | `unreachable(mesaj: StringView) -> Never` | Ulaşılmaması gereken dal; `panic` eşdeğeri ama niyeti belgeler |

- Hepsi `Never` döndürür (4.6) ve bu nedenle her türlü ifade konumunda kullanılabilir.
- `panic` mesajı metin enterpolasyonu kullanabilir: `panic("geçersiz indeks: {i}, uzunluk: {n}")`.
- `todo()` ve `unreachable()` **çekirdek fonksiyonlardır** (anahtar sözcük değildir, T-50); gölgelenebilirler ama önerilmez.
- Panik mesajı ve konumu `std.panic.set_hook(...)` ile özelleştirilebilir (0.1 taslağı; `std.panic` kapsamı S-42).
- Çalışma zamanı panikleri (dizin sınırı, taşma, sıfıra bölme) `panic` ile aynı yoldan gider.

### 11.8 Panik davranışı

- Varsayılan panik davranışı 0.1 taslağında **çözülerek (unwind) sonlanma**dır: yığın çözülürken kapsamdaki değerlerin `Drop` uygulamaları çalışır, ardından süreç sıfır dışı kodla biter. `cantle build --panic=abort` ile doğrudan sonlandırma seçilebilir (S-27).
- **`Drop` sırasında panik olursa süreç doğrudan sonlanır (abort)** (Taslak karar (T-29)); ikinci bir çözülme başlatılmaz.
- Panik yakalama (`catch_unwind` benzeri) 0.1'de **yoktur**; panik her zaman süreç sonlanmasıdır. 0.3'te `Task` sınırında panikler göreve ait olur (16.2).
- `test` gövdesinde bir panik testi **başarısız** yapar; `expect` başarısızlığı da panik yolunu kullanır ama test çerçevesi tarafından yakalanır ve raporlanır.

### 11.9 `@must_use`

`@must_use` özniteliği (14.3) bir fonksiyonun veya türün sonucunun **kullanılmak zorunda** olduğunu bildirir:

```cnt
@must_use
fn kaydet(yol: String, veri: List<u8>) -> Result<(), DosyaHatasi> { todo() }

fn ornek() {
    kaydet("a.txt", [1u8, 2u8])       // UYARI: W0xxx kullanılmayan @must_use değeri
    let _ = kaydet("a.txt", [1u8])    // uyarı yok: açıkça yok sayıldı
}
```

- `Result` ve `Option` türleri 0.1'de **@must_use değildir** (Taslak karar; S-34: tür üzerinde @must_use). Yalnızca açıkça işaretlenmiş fonksiyonlar denetlenir.
- Uyarı `W0xxx`'dir; `cantle build` uyarıyı hata saymaz, `cantle lint` raporlar.
- `let _ = ifade` açık yok saymadır ve uyarıyı susturur (8.3).

### 11.10 C FFI hataları

C fonksiyonları `Result` döndürmez; hata kodları, `errno` veya boş işaretçi (`null`) ile bildirir (15.5):

- Köprü katmanı (elle yazılan ince sarmalayıcı) hata kodunu `enum` hata türüne eşler ve `Result<T, E>` döndürür.
- Ham `extern "c"` çağrısı `unsafe` içinde yapılır; hata denetimi programcının sorumluluğudur.
- `null` dönen C fonksiyonları `Option<*T>` değil, ham işaretçi döndürür; sarmalayıcı `null` denetimini yapar ve `Option<T>`/`Result` üretir.

### 11.11 Kapsamlı örnek

```cnt
use std.io.print

enum YapilandirmaHatasi {
    Dosya(DosyaHatasi),
    Satir { numara: Int, mesaj: String },
}

impl From<DosyaHatasi> for YapilandirmaHatasi {
    fn from(e: DosyaHatasi) -> YapilandirmaHatasi { YapilandirmaHatasi::Dosya(e) }
}

impl Show for YapilandirmaHatasi {
    fn show(self) -> String { self.message() }
}

impl Error for YapilandirmaHatasi {
    fn message(self) -> String {
        match self {
            YapilandirmaHatasi::Dosya(e) => "dosya: {e.message()}",
            YapilandirmaHatasi::Satir { numara, mesaj } => "satır {numara}: {mesaj}",
        }
    }
}

fn ayar_oku(yol: String) -> Result<Map<String, String>, YapilandirmaHatasi> {
    let icerik = std.fs.read_string(yol)?
    var sonuc: Map<String, String> = Map::new()
    var numara = 0
    for satir in icerik.split('\n') {
        numara += 1
        let satir = satir.trim()
        if satir.is_empty() || satir.starts_with("#") { continue }
        let parcalar = satir.split('=')
        if parcalar.len() != 2 {
            return Err(YapilandirmaHatasi::Satir { numara, mesaj: "beklenen anahtar=deger" })
        }
        sonuc.insert(parcalar[0].trim().to_string(), parcalar[1].trim().to_string())
    }
    Ok(sonuc)
}

fn main() {
    match ayar_oku("ayarlar.ini") {
        Ok(ayar) => print("yüklendi: {ayar.len()} anahtar"),
        Err(e) => print("hata: {e.message()}"),
    }
}
```

> **Not:** `std.fs.read_string(yol)?` çağrısındaki `?`, `DosyaHatasi`'nı `From<DosyaHatasi> for YapilandirmaHatasi` uygulamasıyla dönüştürür (11.3). `.context(...)` kullanılsaydı hata önce `BaglamliHata<DosyaHatasi>` olur, bunun için de `impl From<BaglamliHata<DosyaHatasi>> for YapilandirmaHatasi` gerekirdi (11.5; taslak, S-42).

---

<a id="bolum-12"></a>
## 12. Bellek Modeli

### 12.1 İlkeler

Cantle'nin bellek modeli plan §6'nın temel tezidir: **"GC'siz güvenlik"** — çöp toplayıcı yoktur, buna karşın güvenli kodda bellek hataları (kullanım sonrası serbest bırakma, çift serbest bırakma, sarkan işaretçi, veri yarışı) derleme zamanında engellenir.

| İlke | Anlamı |
|---|---|
| **GC yoktur** | Çalışma zamanında duraklama yoktur; bellek serbest bırakma deterministiktir (`drop`). |
| **Değer semantiği varsayılandır** | Atama, geçirme ve dönüş mantıksal kopyadır; koleksiyonlarda kopya copy-on-write ile O(1)'dir (12.6). |
| **Sahiplik tek yönlüdür** | Her değerin tek bir sahibi vardır; taşıma (`sink`, atama, dönüş) sahipliği devreder (12.3, 12.4). |
| **Ödünç sahiplik değildir** | `let T` ve `inout T` geçici erişimdir; ödünç, ödünç aldığı değerden uzun yaşayamaz (12.5, 12.11). |
| **Ömür yazılmaz** | Ömür parametresi sözdizimi yoktur; derleyici bölgeleri çıkarır (12.11). |
| **Güvensizlik açıktır** | Ham işaretçiler, FFI ve tahsis ediciler yalnızca `unsafe` bloğundadır (12.16). |

### 12.2 Yığın ve öbek

Cantle'de bir değerin nerede yaşadığı türüne ve bağlamına göre belirlenir:

| Değer | Yerleşim | Serbest bırakma |
|---|---|---|
| İlkel türler, `Char`, `Bool`, küçük `struct`/`enum`, demet, `Array<T, N>` | **Yığın** (stack; yerel değişkenlerde) veya kapsayıcının içi (satır içi) | Kapsam sonu, otomatik |
| `String`, `List`, `Map`, `Set`, `StringBuilder` | Başlık yığında, **tampon öbekte** (heap) | Başlık kapsam sonunda yıkılır, tampon `drop` ile serbest kalır |
| `Box<T>` | Başlık (işaretçi) yığında, `T` öbekte | `Box` yıkılınca `T` serbest |
| `Shared<T>` | Başlık yığında, denetim bloğu + `T` öbekte | Son `Shared` yıkılınca |
| `region` içindeki `Arena<T>` [0.2] | Bölge bloğu öbekte, toplu | `region` bloğu bitince tek hamlede |
| `Array<T, N>` çok büyükse | Yığın taşmasını önlemek için `Box<Array<...>>` (önerilir) | `Box` kuralı |

- Yığın boyutu derleme zamanında bilinir; öbek tahsisi çalışma zamanındadır ve **açık** bir işlemdir (`List::new`, `String::from`, `Box::new`, `Shared::new`). Gizli tahsis yoktur (12.17'deki `@noalloc`).
- Güvenli kodda "adres" kavramı yoktur; yalnızca sahiplik ve ödünç vardır. Bir değerin adresini sayısal olarak görmek veya saklamak ham işaretçi (`*T`, `*mut T`) gerektirir ve yalnızca `unsafe` içinde yapılabilir (12.16).

### 12.3 Sahiplik kavramı

Her sahipli değerin tek bir **sahibi** vardır: bir değişken, bir alan, bir koleksiyon öğesi, bir `Box`/`Shared` veya bir dönüş değeri. Sahip yıkıldığında değer de yıkılır (12.15).

- **Sahiplik devredilebilir:** `let b = a`, `f(a)` (`sink`), `return a` — kaynak değişken "taşındı" olarak işaretlenir ve bir daha kullanılamaz (12.4).
- **Sahiplik ödünç verilebilir:** `f(&a)` (`inout`), `f(a)` (`let` parametresi) — sahiplik devredilmez (12.5).
- **Sahiplik paylaşılabilir (yalnızca okuma):** `Shared<T>` — birden çok sahip, değişmez erişim (12.12).
- **Sahiplik toplu olabilir:** `region` + `Arena<T>` — bütün düğümler bölgenin sahibidir (12.14, 0.2).

### 12.4 Taşıma (move)

**Taşıma**, sahipli bir değerin bir yerden başka bir yere devredilmesidir. Derleyici taşınan değişkeni **taşınmış** işaretler; sonraki kullanım `E03xx` ("taşınmış değer kullanıldı") hatasıdır.

Taşımanın gerçekleştiği yerler:

| Yer | Örnek |
|---|---|
| Bağlama | `let b = a` |
| `sink` parametresi | `tuket(a)` |
| Dönüş | `return a` / son ifade `a` |
| Yapı/ koleksiyon oluşturma | `Nokta { x: a, y: b }`, `liste.push(a)` |
| Atama | `x = a` |
| `match` deseni (sahiplik eşleme) | `match a { Some(x) => x, ... }` (T-48) |

Kurallar:

- **Kısmi taşıma:** Bir yapının alanı taşınabilir (`let x = n.x`); yapının tamamı artık kullanılamaz ama taşınmayan alanlar kullanılabilir.
- **Taşınmış değişken yeniden atanabilir:** `var` bir değişkene yeni değer atamak yeni bir sahiplik verir (5.6).
- **Döngüde taşıma yok:** Döngü gövdesinde bir dış değişkeni taşımak sonraki yinelemede hatadır; kopya (`.clone()`) veya ödünç gerekir.
- **Ödünç tutan değer taşınabilir mi?** Bir ödünç (`let T` parametresi) taşınabilir/kopyalanabilir (işaretçi kopyası), ama **saklanamaz** (12.5).
- Taşıma **kopya değildir**: kopyalanabilir türler (ilkel, demet, `Array`, `Clone` çağrısı) taşınmaz; `let b = a` onlarda kopyadır.

### 12.5 Ödünç (borrow)

Bir fonksiyona değer vermenin kopyasız yolu **ödünçtür** (plan §6.3):

| Mod | Yazım | Çağrı | Süre | Değiştirebilir mi? |
|---|---|---|---|---|
| Salt-okunur ödünç | `x: T` / `x: let T` | `f(a)` veya `f(&a)` | Çağrı süresi | Hayır |
| Değiştirilebilir ödünç | `x: inout T` | `f(&a)` | Çağrı süresi | Evet (yalnızca `var`) |

- Ödünç **saklanamaz**: bir ödünç parametresi başka bir değişkene bağlanamaz, bir yapının alanına konamaz, bir koleksiyona eklenemez, döndürülemez (dönüş türü `let T` olan özel durum dışında, 12.11).
- **`inout` dışlayıcıdır:** çağrı süresince değere başka hiçbir erişim (okuma veya yazma) yoktur (12.9). Bu, veri yarışının dil düzeyinde engellenmesidir.
- **Salt-okunur ödünçler çoğaltılabilir:** aynı anda birden çok `let` ödünç alınabilir.
- **Ödünç ömrü çağrıyla sınırlıdır:** 0.1'de bir ödüncü değişkende tutmak (`let r = &x`) mümkündür ama `r` yalnızca `x`'in kapsamı içinde yaşar ve `x`'in başka kullanımını engeller (5.7).
- `inout` ödünç yalnızca değiştirilebilir bir yer ifadesinden alınabilir (`var` değişken, `var` alan, `var` dizi öğesi).

### 12.6 Kopyala-üzerine-yaz (CoW)

Büyük değerlerin (`List<T>`, `Map<K, V>`, `Set<T>`, `String`) atamada kopyalanması **ötelenir**:

```cnt
var a = [1, 2, 3]
var b = a            // O(1): aynı tampon paylaşılır (copy-on-write)
b.push(4)            // burada kopyalanır; a hâlâ [1, 2, 3]
```

Kurallar:

- Gözlemlenebilir davranış **her zaman değer semantiğidir**: `b`'yi değiştirmek `a`'yı asla etkilemez. CoW yalnızca bir en iyileştirmedir; program bunu gözlemleyemez.
- CoW, tamponun **paylaşım sayacı** ile uygulanır (atomik olmayan sayaç; 0.1 taslağı). Sayaç 1 ise değiştirme yerinde yapılır; birden çoksa değiştirmeden önce kopyalanır.
- `let b = a` ile `var b = a` arasında fark yoktur; `var` olan değiştirilebilir, `let` olan değil.
- **Açık kopya:** `a.clone()` her zaman ayrı bir tampon üretir (CoW paylaşımından bağımsız).
- **Ödünç ve CoW:** bir koleksiyonu `let` parametresine vermek CoW sayacını artırmaz; ödünç kopya değildir.
- **`Shared<T>` ile fark:** CoW değer semantiğidir (kopya bağımsızdır); `Shared<T>` paylaşımlı sahipliktir (tüm kopyalar aynı değeri görür, değiştirilemez).

### 12.7 `sink` parametreleri ve sahiplik aktarımı

`sink x: T` parametresi sahipliği **alır** (plan §6.3: "`sink` taşır"):

- Çağıran, değeri taşır: `tuket(b)` çağrısından sonra `b` kullanılamaz.
- `sink` parametresi gövdede `var` gibi kullanılabilir (değiştirilebilir) ve `return` ile geri verilebilir (plan §6.3'teki `tuket` örneği: `fn tuket(sink b: Tampon) -> List<u8> { b.veri }`).
- `sink` parametresi bir değeri **saklayabilir** (başka bir yapıya/ koleksiyona koyabilir), çünkü sahibidir.
- `sink` parametresi için `&` yazılmaz: `tuket(b)`, `tuket(&b)` değil (`E00xx`/`E03xx`).
- Bir `sink` parametresi `inout` parametre olarak kullanılamaz (`&x` verilemez), ancak `let` parametre olarak kullanılabilir (ödünç).
- **Tüketici metotlar:** `sink self` alıcısı, nesneyi tüketen metotlardır (6.5): `liste.into_list()` benzeri. 0.1 taslağında `sink self` metotları seyrektir; `sink` çoğunlukla fonksiyon parametresidir.

### 12.8 Geçici değerler ve ifade sahipliği

- Bir ifadenin ürettiği sahipli değer **geçici**dir: bağlanmadığı sürece ifade sonunda (satır sonunda) yıkılır.
- Geçici bir değer `sink` parametreye verilebilir (`tuket(Tampon(veri: []))`) — sahipliği alınır.
- Geçici bir değer `inout` parametreye verilemez (`ekle(&Tampon(veri: []), 1)` hatadır), çünkü değiştirilebilir bir yer değildir.
- **Zincirleme:** `a.b().c()` çağrısında `a.b()` geçici bir değer üretir ve `.c()` ona `let`/`inout` ödünç olarak uygulanır; geçici, ifadenin sonuna kadar yaşar.
- **Dönüş değeri:** fonksiyondan dönen değer çağıranın geçicisidir; bağlanmazsa yıkılır.
- **Yıkım sırası:** aynı ifadedeki geçiciler, oluşturulma sıralarının tersine yıkılır (Taslak; S-26).

### 12.9 Ödünç çakışması denetimi (aliasing)

Derleyici her kullanımda şu kuralı denetler: **bir değer aynı anda ya birden çok salt-okunur ödünç ya da tek bir `inout` ödünç alınabilir; ikisi bir arada olamaz.**

```cnt
fn ornek() -> Int {
    var l: List<Int> = [1, 2, 3]
    let a = l.len()          // salt-okunur ödünç: çağrı bitince serbest
    ekle(&l, 4)              // inout ödünç: çakışma yok
    l.push(5)                // önceki ödünçler bitti: çakışma yok
    a + l.len()
}
```

```cnt
fn topla(l: inout List<Int>, n: Int) -> Int { n }

fn hatali() -> Int {
    var l: List<Int> = [1, 2, 3]
    topla(&l, l.len())   // HATA: `l` önce `inout` ödünç alındı, aynı çağrıda yeniden okundu
}
```

Kurallar:

- **Çağrı süresi kuralı:** `f(&l, l.len())` gibi bir çağrıda argümanlar soldan sağa değerlendirilir (T-40); `&l` `inout` ödünç alındıktan sonra `l.len()` aynı değere erişmek ister → **hata** (`E03xx`). Çözüm: `let n = l.len()` önce hesaplanır.
- **Alan bazlı ayrışma:** Aynı yapının **farklı alanları** aynı anda ödünç alınabilir: `f(&n.x, &n.y)` geçerlidir (alanlar bağımsız yerlerdir). Aynı alan için iki `inout` ödünç hata verir.
- **Koleksiyon öğeleri:** `f(&l[0], &l[1])` 0.1 taslağında **hata**dır (indeksleme çalışma zamanı sınır denetimi nedeniyle ayrışma kanıtlanamaz); öğeleri sırayla ödünç verin.
- **Ödünç ömrü:** bir ödüncün ömrü, son kullanıldığı noktaya kadardır (non-lexical); bu yüzden aşağıdaki kod geçerlidir:

```cnt
fn ornek2() -> Int {
    var l: List<Int> = [1, 2, 3]
    let n = l.len()
    l.push(4)
    l.push(n)
    l.len()
}
```

- **`inout` çağrısı süresince** değere başka erişim yoktur; çağrı içinde değerin adı bile kullanılamaz (çağıranda).
- Çakışma hataları `E03xx` ("ödünç çakışması") kodludur; tanı iki ödüncün nerede başladığını gösterir.

### 12.10 Yinelenme ve ödünç kuralları

`for` döngüsü ve yineleyiciler (4.9.1) ödünç üzerinden çalışır:

- **Salt-okunur yineleme:** `for x in liste` — `liste` çağrı süresince salt-okunur ödünçlüdür; gövdede `liste` değiştirilemez (`push` → `E03xx`). `x` öğenin **ödüncü**dür (kopya değildir); kopya gerekiyorsa `x.clone()` açıkça yazılır (S-38).
- **Değiştirilebilir yineleme:** `for x in liste.iter_mut()` veya `for (i, x) in liste.enumerate_mut()` — döngü değişkeni `inout` bağlar ve yalnızca `var` değişkenle kullanılabilir (T-47): `for p in liste.iter_mut() { p.x += 1.0 }`.
- **Koleksiyon değiştirme yasağı:** yineleme süresince kaynağı `inout` olarak değiştirmek (öğe ekleme/çıkarma) `E03xx`'tir; öğeleri süzerken yeni bir `List` oluşturulur (`filter`, `fold`, 4.9.1).
- **`for` gövdesinde `break`/`continue`** yineleyiciyi bırakır ve ödünçleri serbest bırakır.
- **Sahiplikli yineleme:** `for x in liste.into_iter()` — kaynağı `sink` alır, öğeler sahiplikli (`T`) olarak verilir; kaynak döngü sonrası kullanılamaz.
- **Yineleyici ödünç saklar:** `let it = liste.iter()` — `it` ödünç saklar; `liste` `it` bitene kadar `inout` kullanılamaz (4.9.1, S-37).
- **`@noalloc` ve `for`:** ödünç yineleme tahsis yapmaz; bu yüzden plan §6.6'daki `for (p, v) in fizik.parcaciklar` örneği `@noalloc` fonksiyonda geçerlidir. `(p, v)` demeti, paralel dizilerin (`x` dizisi, `vx` dizisi) öğelerini aynı indeksten `inout`/`let` olarak bağlar; bu özel desenin sözdizimi S-16'da açık soru olarak işaretlenmiştir.

### 12.11 Ömür çıkarımı

Cantle'de **ömür parametresi, ömür işareti veya ömür değişkeni sözdizimi yoktur** (plan §6.4). Derleyici her ödüncün "bölgesini" (region) çıkarır ve şu üç kuralı uygular:

1. **Parametre bölgesi:** bir fonksiyona verilen ödünç, çağrı süresince yaşar.
2. **Dönüş bölgesi:** bir fonksiyon `let T` döndürürse, dönüş ödüncü ya bir `let`/`inout` parametreye ya da `self`'e bağlanır; tek bir parametre varsa belirsizlik yoktur; birden çok ödünç parametresi varsa ve dönüş bunlardan birini seçiyorsa derleyici hangisini kastettiğinizi sorar (`E03xx`, "dönüş ödüncünün kaynağı belirsiz").
3. **Çağıran denetimi:** ödünç döndüren bir fonksiyonun sonucu, çağıranda hangi değere bağlandıysa onun ömrünü alır.

```cnt
fn ilk(parcalar: List<String>) -> let String {
    &parcalar[0]        // dönüş ödüncü tek ödünç parametreye bağlanır
}

fn uzun(parca: let String) -> Int { parca.len() }   // ödünç döndürmez: güvenli
```

Kaçış (escape) hatası:

```cnt
fn yerel_referans() -> let Nokta {
    let p = Nokta(x: 1.0, y: 2.0)
    p            // HATA: p bu fonksiyonun kapsamı bitince yok olacak
}
```

```text
hata[E0310]: `p` ödünç olarak döndürülemez; kapsamından daha uzun yaşıyor
  --> src/main.cnt:3:5
   |
 3 |     p
   |     ^ `p` bu kapsamın sonunda yok edilecek
   |
yardım: değeri kopyalayarak döndür (`p.clone()`) ya da `p`'yi kapsamın dışında tanımla
```

- **Zorlanınca ömür yazdırılmaz:** derleyici ömür çıkarımında zorlanırsa ömür sözdizimi önermez; **kodun yapısını değiştirmeyi** önerir: değeri taşı (`sink`), kopyala (`.clone()`), `Shared<T>` kullan veya bir `region`'a taşı (plan §6.4).
- **Ödünç saklayan türler:** `StringView` (4.6) ödünç saklayan tek standart türdür; 0.1'de bir değişkene bağlanan `StringView` yalnızca kaynağın kapsamı içinde kullanılabilir. Kullanıcı tanımlı türlerin ödünç alanı olamaz (S-37).
- **`inout` projeksiyonu 0.3'te:** bir `inout` parametrenin alanını ödünç döndüren erişimciler 0.3'te gelecektir; 0.1'de erişimciler değer döndürür ya da `inout` doğrudan kullanılır (plan §6.4).
- **Ödünç döndüren fonksiyonların ömrü** `let T` dönüş türüyle gösterilir (5.7, T-05 `let` dönüş türü S-05'te açık soru).

### 12.12 `Shared<T>` ve `Weak<T>`

`Shared<T>`, paylaşılan **değişmez** sahipliktir (referans sayımı; plan §6.5). `clone()` atomik sayacı artırır (T-22); son `Shared` yıkılınca `T` serbest bırakılır.

- **Değişmezlik:** `Shared<T>` içindeki `T` güvenli yoldan değiştirilemez. Değiştirilebilir paylaşım 0.3'te `Shared<Mutex<T>>` (çok iş parçacıklı) veya `Shared<Cell<T>>` (tek iş parçacıklı) ile gelir (12.18).
- **`Weak<T>`** sahiplik vermez; `upgrade() -> Option<Shared<T>>` ile geçici olarak sahiplik alınır. `Weak`, döngüyü kırmak içindir.
- **`new_cyclic`:** kendine referans veren yapılar için `Shared::new_cyclic(|zayif| ...)` geri çağrısı `Weak<T>` alır (Taslak yazım: plan örnekleri `Shared.new_cyclic` yazar; T-38 gereği bu belge `::` kullanır, S-04).

```cnt
use std.io.print
use std.shared

struct Ebeveyn {
    ad: String,
    cocuklar: List<Shared<Cocuk>>,
}
struct Cocuk {
    ad: String,
    ebeveyn: Weak<Ebeveyn>,        // döngüyü kırar: sahiplik yok
}

fn agac_kur() -> Shared<Ebeveyn> {
    Shared::new_cyclic(|kok_zayif| Ebeveyn {
        ad: "kök",
        cocuklar: [Shared::new(Cocuk(ad: "yaprak", ebeveyn: kok_zayif.clone()))],
    })
}

fn main() {
    let kok = agac_kur()
    for c in kok.cocuklar {
        if let Some(e) = c.ebeveyn.upgrade() {
            print("{c.ad} → {e.ad}")
        }
    }
}
```

Kurallar:

- `Shared<T>` yalnızca `T: Send + Sync` ise `Send`'dir [0.3] (S-25).
- **Sızıntı riski:** `Weak` kullanılmayan döngü sızıntı üretir; `cantle lint` yapı alanlarında `Shared<T>` döngüsü sezdiğinde "döngü şüphesi" uyarısı verir (`L0xxx`).
- `Shared<T>` atomik sayaç nedeniyle `Box<T>`'tan pahalıdır; sıcak yolda kullanılmaz (12.17 `@noalloc`).
- `Shared::clone` ve `Weak::upgrade` dışında `Shared` API'si küçüktür: `Shared::new`, `Shared::new_cyclic`, `Weak::new` (boş), `Shared::strong_count`, `Shared::weak_count` (taslak isimler; S-42 benzeri kararlar).

### 12.13 `Box<T>` ve özyinelemeli türler

`Box<T>`, `T`'yi öbekte tutan **tek sahipli** işaretçidir. Kullanım alanları:

- **Özyinelemeli türler:** bir tür kendi alanında kendini satır içi tutamaz; `Box` gerekir:

```cnt
enum Liste {
    Bos,
    Dugum(deger: Int, sonraki: Box<Liste>),
}
```

- **Büyük değerleri taşıma:** `Box::new(Array<u8, 65536>::new())` yığın kullanımını azaltır.
- **Dinamik sahiplik:** `Box<dyn>` yoktur; `Box` somut `T` tutar (10.11).

Kurallar: `Box::new(deger)` tahsis yapar; `*b` (açma) `b`'yi taşır (`let x = *b`); `b.alan` otomatik açma ile erişir (6.6); `Box<T>` `T: Send` ise `Send`'dir [0.3]; `@noalloc` fonksiyonda `Box::new` yasaktır (`E0421`).

### 12.14 `region`, `Arena<T>` ve `Id<T>` [0.2]

`region` bloğu, içindeki tüm düğümlerin sahibi olan **bölge** (arena) oluşturur; blok bitince tek hamlede serbest bırakılır (plan §6.5). Döngüsel grafikler, ağaçlar ve oyun ECS'si için temel araçtır.

```cnt
struct Dugum {
    deger: Int,
    komsular: List<Id<Dugum>>,     // indeks + jenerasyon: güvenli, GC'siz, önbellek dostu
}

fn grafik_isle() {
    region g {
        let a = g.alloc(Dugum(deger: 1, komsular: []))
        let b = g.alloc(Dugum(deger: 2, komsular: []))
        a.komsular.push(b.id())    // a → b
        b.komsular.push(a.id())    // b → a: döngü, ama sorun değil
        gez(a)
    }   // tüm grafik tek hamlede serbest
}
```

Kurallar:

- `g.alloc(deger)` bölgeye yerleştirir ve `Arena<T>` tutamacı döndürür; `Id<T>` jenerasyonlu tutamaçtır (`t.id()`).
- **Ömür:** bölge içindeki değerler yalnızca `region` bloğu içinde kullanılabilir; blok dışına taşınamaz (`E03xx`). Bölge tutamacı (`g`) blok dışına çıkamaz.
- **`Id<T>` güvenliği:** silinen veya jenerasyonu değişen bir tutamaçla erişim çalışma zamanında `Option` döndürür (geçersiz tutamaç `None`); `Id<T>`'nin geçersizleşme kuralları S-33'te açıktır.
- **Bölge tahsisi öbek tahsisidir:** `@noalloc` fonksiyon `region` açamaz ve `alloc` çağıramaz; bölgeyi kuran fonksiyon `@noalloc` olamaz (12.17).
- `region` 0.2 sürümündedir; 0.1'de derleyici "bu sürümde desteklenmiyor" (`E01xx`) tanısı verir (16.5).
- **Taslak karar:** `region` bloğunun değeri son ifadesidir; bölge içindeki `Shared`/`Box` değerleri blok sonunda normal kurallarıyla yıkılır.

### 12.15 `Drop` ve yıkım sırası

Bir değer kapsamdan çıktığında (blok sonu, `return`, `break`/`continue`, panik) **yıkılır**: önce `Drop` arayüzünü uygulayan türün `drop` metodu (10.7), sonra alanları sırayla.

- **Yıkım sırası:** yerel değişkenler **tanımlanma sıralarının tersine** yıkılır (Taslak; S-26). Aynı ifadedeki geçiciler oluşturulma sıralarının tersine yıkılır.
- **`Drop`:** `interface Drop { fn drop(inout self) }`; `drop` metodu `inout self` alır, gövdesi panikleyebilir ama **panik yıkım sırasında** panikleyen `drop` süreci durdurur (T-29: çift panik = abort).
- **Taşınmış değer yıkılmaz:** taşınan değerin yeni sahibi yıkar; eski kapsam yıkım yapmaz.
- **`Drop` ve `Clone`:** `Drop` uygulayan bir tür `Clone` türetmemeli (derleyici `E09xx` uyarısı verir); elle `clone` yazılabilir.
- **Gölgeleme (shadowing):** `let x = ...; let x = ...` — eski `x` gölgelenme noktasında (yeni bağlamanın tanımlandığı yerde) yıkılır (T-28).
- **`drop` fonksiyonu:** `std.core.drop(deger)` bir değeri erken yıkmak için kullanılabilir (taslak isim).
- **Kaynak sızıntısı:** dosya, soket gibi işletim sistemi kaynakları da `Drop` ile kapatılır (`std.fs.File`).

### 12.16 Ham işaretçiler ve `unsafe`

Güvenli kodun dışına çıkan tek kapı `unsafe` bloğudur (plan §5.8, §6.7):

```cnt
@repr(c)
struct Baslik { uzunluk: u32, tur: u16 }

unsafe fn tamponu_kopyala(kaynak: *u8, hedef: *mut u8, n: Int) {
    var i = 0
    while i < n {
        // Gerekçe: `kaynak` ve `hedef` en az `n` bayt geçerli ve çakışmıyor (çağıran sözleşmesi).
        *hedef.add(i) = *kaynak.add(i)
        i += 1
    }
}
```

Kurallar:

- **Ham işaretçi türleri:** `*T` (okunabilir) ve `*mut T` (yazılabilir). Güvenli kodda ham işaretçi yoktur; `unsafe` bloğu veya `unsafe fn` gerekir.
- **İzin verilen işlemler:** ham işaretçi oluşturma/okuma (`&x` adresi `unsafe` içinde), `*p` okuma/yazma, `p.add(n)`, `transmute`, FFI çağrıları, özel tahsis edici API'leri.
- **İşaretçiye dönüştürme:** `&x` (paylaşımlı ödünç) `*T` verir; `&mut x` yalnızca `var` bir yerden alınabilir ve `*mut T` verir. Ham işaretçi ödünç değildir: `*p` ile okunur/yazılır, ödünç bekleyen bir yere geçirilecekse `unsafe` içinde yeniden ödünç alınır (`&*p`, `&mut *p`).
- **Gerekçe zorunludur:** her `unsafe` bloğu, önündeki yorumda gerekçesini taşımalıdır; `cantle lint` "unsafe gerekçesi eksik" uyarısı verir (`L0xxx`).
- **`unsafe fn`** çağrısı da `unsafe` blok içinde yapılmalıdır; `unsafe` bir bloğun içinde güvenli fonksiyon çağırmak serbesttir.
- **Tanımsız davranış:** güvenli alt küme UB içermez; `unsafe` içindeki hatalar (geçersiz işaretçi, çift serbest bırakma, veri yarışı) çağıranın sorumluluğundadır. **Cantle Miri** (0.3) `unsafe` kodun UB'sini çalışma zamanında yakalar; `unsafe` içeren her kütüphane CI'da Miri'den geçmelidir.
- **Standart kütüphane** `unsafe`'i içeride kullanır, dışarıya güvenli API sunar; ekosistemde `unsafe` kullanan paketlerin oranı hedef olarak %5'in altındadır.
- **`unsafe` ve ödünç:** `unsafe` bloğu ödünç denetimini kapatmaz; yalnızca ham işaretçi işlemlerine izin verir.

### 12.17 `@noalloc`: sıcak yol garantisi

`@noalloc` özniteliği, bir fonksiyonun (ve çağırdıklarının) **öbek tahsisi yapamayacağını** derleyiciye kanıtlatır (plan §6.6). Oyun döngüsü, ses, fizik, çekirdek döngüler ve GPU çekirdekleri için "gerçek zamanlı" garanti budur.

```cnt
@noalloc
fn kare_adimi(fizik: inout Fizik, dt: Float) {
    for (p, v) in fizik.parcaciklar {     // ödünç yineleme: tahsis yok
        p.x += v.x * dt
        p.y += v.y * dt
    }
}

@noalloc
fn hatali() -> List<Int> {
    let l = [1, 2, 3]        // E0421
    l
}
```

```text
hata[E0421]: `@noalloc` fonksiyonu heap tahsisi yapamaz
  --> oyun/kare.cnt:8:13
   |
 8 |     let l = [1, 2, 3]
   |             ^^^^^^^^^ `List<Int>` tamponu heap'te ayırır
   |
yardım: `Array<Int, 3>` (sabit boyut, stack'te) kullan ya da `@noalloc`'u kaldır
```

Kurallar:

- **Yasak işlemler:** `Box::new`, `Shared::new`, büyüyen `List` (`push`, `[1, 2, 3]` gibi `List` çıkarımı), `String` birleştirme (`{}` içeren biçimleme, `String::from`), `region.alloc`, tahsis eden herhangi bir fonksiyon çağrısı, panikleyen işlemler dışında her şey.
- **Serbest işlemler:** aritmetik, `Array<T, N>`, demet, yapı, ödünç yineleme, `print`'in tahsissiz sürümü değil — `print` biçimleme tahsis edebilir, bu yüzden `@noalloc` fonksiyonda `print` çağrısı `E0421`'dir (taslak karar; 0.2'de tahsissiz bir hata kanalı eklenebilir).
- **Panik:** `@noalloc` fonksiyonlar panikleyebilir (panik ayırma gerektirmez; süreç sonlanır). `@no_panic` ayrı bir öznitelik olarak 0.5'te gelir (16.4).
- **Generikler:** generik `@noalloc` fonksiyonlar tüm somutlaşmalarında tahsissiz olmalıdır; aksi hâlde derleme hatası (`E0421`).
- **`region`:** `@noalloc`, `region` tahsisini de yasaklar (bölge de sonuçta öbektir); bölgeyi çağıran fonksiyon `@noalloc` olamaz, ama bölge içindeki kod tahsissizse (yalnızca okuma/hesap) olabilir.
- **Denetim kapsamı:** `@noalloc` bir çağrı grafiği denetimidir; gövdede çağrılan fonksiyonlar da `@noalloc` işaretli olmalıdır (aksi hâlde derleyici tahsissizliği kanıtlayamaz).

### 12.18 `Send`, `Sync`, `Mutex`, `Cell`, `Atomic` [0.3]

Eşzamanlılık 0.3'te gelir (16.2); bellek modeli bugünden hazırdır:

| Araç | Kapsam | Anlamı |
|---|---|---|
| `Send` | İşaretçi arayüzü [0.3] | Değer başka iş parçacığına **taşınabilir** |
| `Sync` | İşaretçi arayüzü [0.3] | Değere başka iş parçacıklarından **ödünçle** erişilebilir |
| `Mutex<T>` | `std.sync` [0.3] | Karşılıklı dışlama kilidi; `lock() -> MutexGuard<T>` (guard `Drop` ile kilidi bırakır) |
| `RwLock<T>` | `std.sync` [0.3] | Çok okuyucu / tek yazıcı |
| `Cell<T>` | `std.cell` [0.3] | Tek iş parçacıklı iç değiştirilebilirlik; kopyala-oku / değiştir (`get`, `set`) |
| `AtomicU64`, `AtomicBool`, `AtomicUsize`... | `std.sync` [0.3] | Atomik işlemler (`load`, `store`, `fetch_add`, `compare_exchange`) |
| `Channel<T>` | `std.task` [0.3] | Aktör/ görev mesajlaşması |

Kurallar:

- **Veri yarışı yoktur:** paylaşılan değiştirilebilir durum ya `Mutex`/`RwLock`/`Atomic` ile ya da aktör (mesaj geçirme) ile kurulur; `Shared<T>` değişmezdir (12.12).
- `Shared<T>` yalnızca `T: Send + Sync` ise `Send + Sync`'tir; `Weak<T>` için bu karar S-25'te açıktır.
- `Mutex<T>` `T: Send` ise `Sync`'tir; `Cell<T>` `Send` ama `Sync` değildir.
- **Kilit zehirlenmesi yoktur (taslak):** `lock()` panik sonrası da kilidi döndürür; kilit sırası ihlalleri (deadlock) derleyici tarafından denetlenmez.
- `Send`/`Sync` otomatik işaretçi arayüzleridir: `unsafe interface Send {}` biçiminde bildirilir ve elle uygulanabilir (10.7).

### 12.19 Karar ve özet tablosu

| İhtiyaç | Araç | Bölüm | Sürüm |
|---|---|---|---|
| Tek sahip, kopyasız geçiş | `sink` | 12.7 | 0.1 |
| Geçici değiştirme | `inout` | 12.5 | 0.1 |
| Okuma paylaşımı, kopyasız | `let T` ödünç | 12.5 | 0.1 |
| Değer kopyası (CoW) | `var b = a`, `.clone()` | 12.6 | 0.1 |
| Özyinelemeli tür | `Box<T>` | 12.13 | 0.1 |
| Paylaşımlı, değişmez grafik | `Shared<T>` + `Weak<T>` | 12.12 | 0.1 |
| Döngüsel grafik, toplu ömür | `region` + `Arena<T>` + `Id<T>` | 12.14 | 0.2 |
| Çok iş parçacıklı paylaşım | `Mutex`/`RwLock`/`Atomic` | 12.18 | 0.3 |
| Tek iş parçacıklı iç değiştirme | `Cell<T>` | 12.18 | 0.3 |
| Sıcak yolda tahsissizlik | `@noalloc` | 12.17 | 0.1 |
| Ham bellek / C | `unsafe`, `*T`, `*mut T` | 12.16 | 0.1 |

**Plan §6.8'in dürüst özeti:** bu model (1) sıfır GC duraklaması, (2) deterministik kaynak yönetimi, (3) küçük çalışma zamanı, (4) döngüsel grafikler, (5) çoğu kodda ömür/ödünç yazmamak ve (6) `@noalloc` ile kanıtlanmış sıcak yollar sağlar; bedeli olarak döngüsel grafiklerde tasarım disiplini, paylaşılan değiştirilebilir durumda `Mutex`/`Cell`/aktör, sınırlarda (inout, sink, region) ödünç denetimi, `Shared<T>`'ın atomik maliyeti ve `Weak` sızıntı riski kalır.

---

<a id="bolum-13"></a>
## 13. Modüller ve Paketler

### 13.1 Kaynak dosyaları ve modül ağacı

Plan §5.7'nin kuralı üç cümledir: **dosya = modül; klasör = modül ağacı; paket = `Cantle.toml` ile tanımlı en küçük derleme birimi.**

| Kavram | Kural |
|---|---|
| Uzantı | `.cnt` (zorunludur) |
| Kodlama | UTF-8, BOM'suz önerilir (BOM yoksayılır, T-02); satır sonu `\n` (CRLF okunur, biçimlendirici `\n` yazar) |
| Dosya adı | Modül adıdır: `geo.cnt` → `geo`. Ad, `lower_snake_case` tanımlayıcı olmalıdır (`E00xx`) |
| Kök dosya | İkili pakette `src/main.cnt`, kütüphane paketinde `src/lib.cnt` |
| Klasör | Modül ağacı: `src/geo/sekilli.cnt` → `geo.sekilli`; `src/geo.cnt` ile `src/geo/` birlikte var olabilir |
| Dosya içi | Öğeler (`fn`, `struct`, `enum`, `interface`, `impl`, `use`, `mod`, `test`, `bench`, `extern`) herhangi bir sırada; `use` ve `mod` bildirimleri **önerilir** dosyanın başına yazılır |
| Gizli dosyalar | `_` ile başlayan dosyalar modül değildir; derleyici yoksayar |

**Taslak karar:** `mod.cnt`/`lib.cnt` gibi özel dosya adları yoktur; modülün kökü kendi dosyasıdır (13.2). Bir dosyanın alt modülleri klasörüyle aynı addadır.

### 13.2 `mod` bildirimleri ve modül yolları

Bir dosyanın başka bir modülü kullanabilmesi için onu **bildirmesi zorunludur**:

```cnt
// src/main.cnt
mod geo
use geo.Nokta
use std.io.print

fn main() {
    let p = Nokta(x: 1.0, y: 2.0)
    print("{p.x}")
}
```

```cnt
// src/geo.cnt
pub struct Nokta { pub x: Float, pub y: Float }
```

Kurallar:

- `mod ad` bildirimi (içeriksiz), `ad.cnt` dosyasını (ya da `ad/` klasörünü) arar: önce aynı klasörde, sonra `src/` kökünde.
- **İç içe modüller:** `src/geo.cnt` içinde `mod sekilli` yazılırsa aranan dosya `src/geo/sekilli.cnt`'dir. Yol `geo.sekilli` olur.
- **Satır içi (inline) modül:** `mod testler { ... }` gövdesiyle yazılabilir (dilbilgisi destekler). 0.1'de satır içi modüllerin görünürlük ve yol kuralları **Açık soru S-20**'dir; dosya tabanlı modüllerle aynı kurallara tabidir (Taslak karar).
- **Kök modül:** `src/main.cnt` ya da `src/lib.cnt` kök modüldür; modül yolu kökten başlar (`geo.Nokta`, `geo.sekilli.Dikdortgen`).
- **Yol ayırıcı:** modül yolları `.` ile yazılır (T-38: `::` tür düzeyi ilişkili öğeler içindir, `.` modül yolları ve değer erişimi içindir; S-04).
- **Tekrar bildirim hatadır:** aynı modülü iki kez `mod` ile bildirmek ya da aynı ada iki dosya sağlamak `E00xx`'tir.
- **Döngüsel modüller serbesttir:** `a.cnt` `b`'yi, `b.cnt` `a`'yı kullanabilir; modüller derleme birimleri içinde tek bir tür grafiği oluşturur (10.2'deki "her tür her yerde görülebilir" kuralı).
- **Bir dosya yalnızca kök modülden erişilebilen modül ağacına katılır:** `mod` ile bildirilmeyen dosya derlenmez.

### 13.3 `use` bildirimleri

`use`, bir modül yolundaki **öğeyi** (tür, fonksiyon, sabit, arayüz) geçerli kapsama tanıtır:

```cnt
use std.io.print
use geo.Nokta
use geo.sekilli.Dikdortgen as Dikdortgen
use std.collections.List
```

| Biçim | Anlamı | 0.1 |
|---|---|---|
| `use a.b.c` | `c`'yi tanıtır | Evet |
| `use a.b.c as d` | `c`'yi `d` adıyla tanıtır | Evet |
| `use a.b.*` | `a.b` modülünün bütün **public** öğelerini tanıtır | Evet (dilbilgisi `.*` destekler) |
| `use a.b.{c, d}` | Grup | **Hayır** — dilbilgisinde yok (Açık soru S-12) |
| `use a.b` (modülün kendisi) | Modülü `b` adıyla tanıtır; `b.c` diye erişilir | Evet |
| `pub use a.b.c` | Dışa yeniden aktarım | Evet (dilbilgisi `pub use` destekler; Taslak karar) |

Kurallar:

- `use` **yalnızca ad tanıtır**, kod üretmez; kullanılmayan `use` `W0xxx` uyarısıdır.
- Aynı adı iki kez tanıtmak `E00xx`'tir; `as` ile çözülür.
- Yerel bir öğe (aynı modüldeki `fn`/`struct`), `use` ile tanıtılan addan **önceliklidir** (gölgeler).
- **Ön bilgi (prelude):** dilin çekirdek türleri (`Int`, `Float`, `Bool`, `Char`, `String`, `StringView`, `Option`, `Result`, `List`, `Map`, `Set`, `Array`, `Box`, `Shared`, `Weak`, `Iterator`, `Iterable` ve standart arayüzler) her dosyada **otomatik olarak** görünürdür; `use` gerekmez. `print`, `eprintln`, dosya işlemleri gibi G/Ç öğeleri prelude'da **değildir**: `use std.io.print` yazmak zorunludur (Taslak karar; S-31).
- **Tam nitelikli kullanım:** `use` olmadan `std.io.print("...")` yazmak geçerlidir; modül yolunun ilk bileşeni kök modül ya da bir dış paketin adıdır.
- **Paketler arası:** başka bir paketin öğesine `paket_adi.öğe` yoluyla erişilir (bağımlılık `Cantle.toml`'da bildirilmişse); `use paket_adi.öğe` önerilir.

### 13.4 Görünürlük (`pub`)

**Varsayılan görünürlük özeldir** (modül içi): bir öğe yalnızca kendi modülünden ve onun alt modüllerinden erişilebilir.

| Öğe | Özel (varsayılan) | `pub` |
|---|---|---|
| `fn` | Modül içi | Bütün paket ve dışarıdan (kütüphane API'si) |
| `struct` | Tür modül içi | Tür her yere görünür; **alanlar ayrıca `pub` olmalıdır** |
| `struct` alanı | Yalnızca tanımlı olduğu modül | `pub x: Float` |
| `enum` | Tür modül içi | Tür ve **bütün varyantları** her yere görünür (varyant başına görünürlük yoktur) |
| `interface` | Modül içi | Arayüz ve metotları her yere görünür |
| `impl` | — | `impl` bloklarında görünürlük yazılmaz; metot `pub` olabilir |
| `type` (takma ad) | Modül içi | Her yere görünür |
| `const` | Modül içi | Her yere görünür |
| `mod` | Alt modül yalnızca üst modülden erişilir | `pub mod` alt modülü dışa açar |
| `extern "c"` bloğu | Modül içi | `pub extern "c"` blokları dışa açılır |
| `test` / `bench` | Her zaman özel | `pub test` yoktur |

Kurallar:

- `pub struct` ile `pub` alanların karışımı serbesttir: `pub struct Nokta { pub x: Float, y: Float }` — `y` yalnızca `geo` modülünden okunur.
- **Erişilebilirlik kuralı:** bir öğeye `a.b.c` yoluyla erişmek için `a`, `b` ve `c`'nin her birinin görünürlük zinciri boyunca erişilebilir olması **zorunludur**; aksi hâlde `E02xx` ("özel öğe").
- **`impl` blokları türü tanımlayan modülde yazılır** (T-37, plan §7.2): başka modülde tür için `impl` yazmak `E09xx`'tir.
- **`pub(crate)`, `pub(super)`, `pub(in ...)` 0.1'de yoktur** (dilbilgisinde de yoktur; **Açık soru S-11**).
- `@derive` ile üretilen uygulamalar, türetildiği öğenin görünürlüğünü alır ve belgelerde görünür (T-57).
- **Alan gizliliği ve yapı değişmezi:** `pub` olmayan alanlar, yapının değişmezlerini korumak içindir; başka modül `Nokta { x: 1.0, y: 2.0 }` değişmezini tüm alanlar `pub` değilse **kuramaz** (`E02xx`). Kurucu fonksiyon (`Nokta::yeni(...)`) bu durumda gereklidir.

### 13.5 Paket: `Cantle.toml` ve `Cantle.lock`

Paket, `Cantle.toml` ile tanımlı en küçük derleme birimidir (plan §14.1):

```toml
[package]
name = "web-sunucu"
version = "0.1.0"
edition = "2026"
license = "MIT OR Apache-2.0"
description = "Örnek Cantle web sunucusu"

[dependencies]
cantle-web = "0.5"
json = "1.2"
# Yabancı kaynaklı paketler (Bölüm 16)
numpy  = { source = "pypi", version = "2.1", bridge = "auto" }
sqlite = { source = "c", version = "3.45", headers = "vendor/sqlite3.h" }

[dev-dependencies]
fuzz = "0.2"

[profile.release]
lto = true
panic = "abort"
```

| Bölüm / alan | Anlamı | Zorunlu |
|---|---|---|
| `[package] name` | Paket adı (`lower-kebab-case`); kayıt defterinde tekil | Evet |
| `[package] version` | Semver (`MAJOR.MINOR.PATCH`) | Evet |
| `[package] edition` | Dil edition'ı; 0.1 için `"2026"` | Evet |
| `[package] license`, `description` | Lisans (SPDX ifadesi), açıklama | Önerilir |
| `[dependencies]` | `ad = "sürüm"` ya da ayrıntılı tablo (`source`, `version`, `bridge`, `headers`, `features`) | Hayır |
| `[dev-dependencies]` | Yalnızca `test`, `bench`, örnekler için | Hayır |
| `[profile.release]` | `lto = true`, `panic = "abort"` gibi kod üretim profili | Hayır |

Kurallar:

- **Tek kilit dosyası (`Cantle.lock`):** tüm paketlerin (Cantle ve yabancı) tam sürümleri, kaynak URL'leri, sha256 özetleri, köprü türü ve platform bilgisi burada tutulur. `Cantle.lock` **depoya eklenmelidir**; `cantle build --locked` ve `--frozen` tekrarlanabilirlik içindir (plan §14.1).
- **Kayıt defteri:** `pkg.cantle.dev`; seyrek dizin (sparse index) + CDN; değişmez tarball'lar; kapsamlı adlar (`@kullanici/paket`) doğrulanmamış yayıncılar içindir.
- **Yabancı kaynaklar:** `source = "pypi" | "npm" | "crates" | "c" | ...` alanı, paketin Cantle Bridge ile getirildiğini belirtir (16.6).
- **Çalışma alanı (workspace):** 0.1'de tek paketlik dizinler desteklenir; çok paketli çalışma alanı 0.2'de gelecektir (Taslak karar).
- **Çevrimdışı:** `--offline`; bağımlılıklar `Cantle.lock` ve içerik-adresli önbellekten (`~/.cantle/cache`) yeniden üretilir.

### 13.6 Standart kütüphane katmanları ve modül adları

Plan §15.1'in katmanları:

| Katman | İçerik | Tahsis | Platform |
|---|---|---|---|
| `core` | İlkeller, `Option`, `Result`, yineleyiciler, dilimler, `StringView`, aritmetik, SIMD türleri, `Show`/`Format`, `Drop`, `Clone`, `Eq`, `Ord`, `Hash` | Yok | Yok (gömülü/çekirdek için) |
| `alloc` | `Box`, `Shared`, `Weak`, `List`, `String`, `Map`, `Set`, `Arena`, `Id` | Var | Yok |
| `std` | `io`, `fs`, `net`, `thread`, `sync`, `time`, `env`, `process`, `path`, `collections`, `json`, `regex`, `rand`, `hash`, `unicode`, `fmt`, `num`, `iter` | Var | Var (Windows/macOS/Linux) |
| `test` | `test`, `bench`, `expect`, `assert`, özellik testi (0.4), fuzz hedefi | Var | Var |

**Modül adları ve 0.1 durumu (taslak):**

| Modül yolu | İçerik | Sürüm |
|---|---|---|
| `std.core` | İlkeller, `Option`, `Result`, standart arayüzler; prelude'un kaynağı | 0.1 |
| `std.io` | `print`, `println`, `eprintln`, `read_line`, `stdout`, `stderr`, `BufReader`/`BufWriter` | 0.1 |
| `std.fs` | `File`, `read_to_string`, `write`, `metadata`, `Path` | 0.1 |
| `std.env` | `args() -> List<String>`, `var(ad) -> Option<String>`, `cwd()` | 0.1 |
| `std.process` | `exit(kod)`, `Command`, `Command::output()` | 0.1 |
| `std.collections` | `List`, `Map`, `Set`, `Deque`, `BinaryHeap`; 0.3'te `BTreeMap` | 0.1 |
| `std.shared` | `Shared`, `Weak` | 0.1 |
| `std.mem` | `Box`, `swap`, `replace`, `size_of`, tahsis edici API'si (yalnızca `unsafe`) | 0.1 |
| `std.panic` | `panic`, `todo`, `unreachable`, geri izleme kancaları | 0.1 |
| `std.crypto` | `sha256`, `blake3`, `random_bytes` (yalnızca hash ve güvenli rastgelelik) | 0.1 |
| `std.fmt` | Biçimleme yardımcıları, `Format` uygulamaları | 0.1 |
| `std.num` | Sayısal yardımcılar, `parse_int`, `parse_float` | 0.1 |
| `std.iter` | Yineleyici adaptörleri (`map`, `filter`, `fold`, `zip`, `enumerate`) | 0.1 |
| `std.time` | `Instant`, `Duration`, `sleep` | 0.1 |
| `std.path` | Yol birleştirme, uzantı, normalleştirme | 0.1 |
| `std.json` | JSON ayrıştırma ve yazma | 0.1 |
| `std.regex` | Düzenli ifadeler | 0.1 |
| `std.rand` | Sahte rastgele sayı üreteçleri (kriptografik olmayan) | 0.1 |
| `std.hash` | Hash yardımcıları, `Hasher` yoktur (10.7: `Hash` arayüzü) | 0.1 |
| `std.unicode` | Grapheme kümeleri, normalleştirme | 0.1 |
| `std.net` | TCP/UDP soketleri; HTTP istemcisi 0.2'de | 0.2 |
| `std.thread`, `std.sync`, `std.task` | İş parçacığı, `Mutex`/`RwLock`/`Atomic`, `Task`/`Channel` | 0.3 |

Kurallar (plan §15.2): `std` içinde **gizli global durum, gizli tahsis, gizli iş parçacığı yoktur**; her maliyet belgelenir. `std`'nin `unsafe` kullanan modülleri (allocator, string, io) Miri'den geçer. TLS ve kriptografi (hash dışında) **kendi elimizle yazılmaz**: doğrulanmış C kütüphaneleri köprüyle gelir.

### 13.7 Giriş noktası `main` ve derleme birimleri

- **İkili paket:** `src/main.cnt` içinde `fn main()` **zorunludur**. `main` parametresizdir ve `()` döndürür; 0.1'de `main` `Result` döndüremez (**Açık soru S-22**), hata olduğunda paniklenir ya da `std.process.exit(1)` çağrılır.
- **Komut satırı argümanları:** `main` parametre almaz; argümanlar `std.env.args()` ile alınır (T-39).
- **Kütüphane paketi:** `src/lib.cnt`; `main` yoktur, `pub` öğeler dışarıya açılır.
- **Testler:** `test` blokları `main` olmadan da derlenip çalıştırılır (`cantle test`); `test` blokları **üretim derlemesine girmez** (plan §5.7).
- **Derleme birimi:** kök dosya (`main.cnt`/`lib.cnt`) ve `mod` ile ulaşılan bütün dosyalar; ayrı derleme yoktur (0.1'de artımlı derleme dosya ve sorgu düzeyindedir, plan §13.3).
- **Hedefler:** çapraz derleme `cantle build --target <hedef>`; Tier 1 hedefleri 0.1'de `x86_64-pc-windows-msvc`, `x86_64-apple-darwin`, `aarch64-apple-darwin`, `x86_64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`'dur.

### 13.8 `cantle` komut satırı (özet)

`cantle` tek bir ikilidir; derleyici, paket yöneticisi, biçimlendirici, linter, test/benchmark çalıştırıcı, LSP, REPL, dokümantasyon üretici, profiler ve hata ayıklayıcı ön yüzünü içerir (plan §11.2):

| Komut | Ne yapar |
|---|---|
| `cantle new <ad>` | Yeni proje iskeleti (ikili, kütüphane, web, CLI, oyun şablonları) |
| `cantle init` | Var olan klasörü Cantle paketine çevirir |
| `cantle add <paket>` | Bağımlılık ekler (`--from pypi/npm/crates/...` yabancı kaynak) |
| `cantle build [--release] [--target ...]` | Derler; artımlı, paralel, önbellekli; `--locked`, `--frozen`, `--offline` |
| `cantle run [--watch] [--stats]` | Derler ve çalıştırır; `--watch` dosya değişince yeniden çalıştırır; `--stats` tahsis/süre raporu |
| `cantle test [--filter] [--coverage] [--fuzz]` | Testler; kapsam; fuzz hedefi |
| `cantle bench [--compare baseline]` | Benchmark; istatistik (medyan, p95, güven aralığı) |
| `cantle fmt [--check]` | Biçimlendirir (tek doğru biçim) |
| `cantle lint` | Lint (unsafe gerekçesi, kullanılmayan sonuç, döngü şüphesi...) |
| `cantle doc [--open]` | Dokümantasyon üretir (doc testleri dahil) |
| `cantle repl` | Etkileşimli REPL (Cranelift JIT) |
| `cantle lsp` | Dil sunucusu |
| `cantle dbg` | Hata ayıklayıcı (DAP; LLDB/GDB arka uçları) |
| `cantle profile` | Örneklemeli profiler, alev grafiği |
| `cantle publish` / `cantle audit` / `cantle update` | Kayıt defteri işlemleri; güvenlik denetimi; güncelleme |
| `cantle target add <hedef>` | Çapraz derleme hedefi kurar |
| `cantle tree` / `cantle why <paket>` | Bağımlılık ağacı; bir bağımlılığın neden geldiği |
| `cantle install <araç>` | Kayıt defterinden CLI aracı kurar (`~/.cantle/bin`) |
| `cantle bind c --header <başlık> --library <kütüphane>` | C başlığından `extern "c"` bildirimleri üretir (15.6) |
| `cantle --explain <kod>` | Tanı kodunun açıklaması, örneği ve yanlış/doğru kodunu gösterir (17.7) |
| `cantle eval "<ifade>"` | Tek satırlık ifade değerlendirir |
| `cantle help <konu>` | Konu yardımı |

Ek kurallar: `#!/usr/bin/env cantle` ile `.cnt` dosyaları doğrudan çalıştırılabilir; tanılar renkli, hizalanmış ve `--json` çıktılıdır; CLI başlangıcı < 30 ms, küçük değişikliklerde artımlı derleme < 1 s hedeflenir.

### 13.9 Sürümleme, edition ve uyumluluk

- **Edition:** 0.1'in edition'ı `2026`'dır. `std` dile edition ile bağlıdır; 1.0'dan sonra kırıcı değişiklik yalnızca yeni edition'da gelir (plan §15.2).
- **Kullanımdan kaldırma:** en az bir sürüm önceden duyurulur; `@deprecated` ile işaretlenir (14.3) ve derleyici `W0xxx` uyarısı üretir.
- **Sürüm sabitleme:** `cantle-toolchain.toml` (`channel = "0.3"`) proje bazlı araç zinciri seçer; `cantleup` kanalları `stable`, `beta`, `nightly`'dir (plan §14.6).
- **Kararlılık:** 0.x sürümlerinde küçük sürümler kırıcı olabilir; bu belge bir **taslaktır** ve 0.1 yayımına kadar değişebilir (1.2).

---

<a id="bolum-14"></a>
## 14. Öznitelikler, Test ve Benchmark Sözdizimi

### 14.1 Öznitelik kavramı ve genel kurallar

Bir **öznitelik** (`@ad` veya `@ad(argümanlar)`), kendisinden sonra gelen **öğeye** (fonksiyon, yapı, enum, arayüz, `impl`, `const`, `type`, `extern` bloğu) bağlanan derleme zamanı meta verisidir.

```ebnf
attribute      = "@" IDENT [ "(" [ attr_args ] ")" ] ;
attr_args      = attr_arg { "," attr_arg } [ "," ] ;
attr_arg       = [ IDENT ":" ] ( IDENT | literal | "-" INT_LIT ) ;
```

Kurallar:

- Öznitelikler bir öğenin **başına**, kendi satırında yazılır; birden çok öznitelik alt alta yazılabilir ve aynı öznitelik (14.2'deki `@derive` dışında) **tekrar edilemez** (`E01xx`).
- Öznitelik adları `snake_case`'tir (`@must_use`, `@noalloc`, `@repr(c)`).
- Argümanlar tanımlayıcı (`c`, `ignore`), metin değişmezi (`"..."`), sayı değişmezi veya `ad: deger` biçiminde olabilir. Öznitelik argümanları **ifade değildir**: sabit ve tanımlayıcıyla sınırlıdır.
- **0.1'de tanımlı öznitelikler yalnızca öğelere uygulanır.** Dilbilgisi, alan, varyant ve deyim başında da öznitelik yazımını ayrıştırır (3.2); ancak 0.1'de bu konumlar için tanımlı bir öznitelik yoktur, dolayısıyla böyle bir yazım `E01xx` ("bilinmeyen öznitelik") hatasıdır. Parametre ve `match` kolu üzerine öznitelik yazmak ise sözdizimi hatasıdır (`E00xx`).
- Bilinmeyen öznitelik adı `E01xx` ("bilinmeyen öznitelik") hatasıdır; bir özniteliğin yanlış türde öğeye uygulanması (ör. `@derive` bir fonksiyona) yine `E01xx`'tir.
- **Öznitelikler kullanıcı tanımlı değildir:** 0.1'de kendi özniteliğinizi tanımlamak (makro/prosedürel öznitelik) yoktur; ileri sürümlerde de planlanmamıştır (plan §4: "makro yoktur").
- 0.1'de tanınan özniteliklerin tam listesi 14.8'dedir.

### 14.2 `@derive`

`@derive(...)`, yapı ve enumlarda standart arayüzlerin uygulamalarını üretir. Ayrıntılı kurallar, türetilebilir arayüz tablosu ve türetme kuralları **9.7**'dedir; burada yalnızca öznitelik biçimi özetlenir:

```cnt
@derive(Eq, Ord, Hash, Clone, Show)
pub struct Surum {
    pub ana: UInt16,
    pub yan: UInt16,
    pub yama: UInt16,
}

@derive(Eq, Clone, Show)
pub enum Yon {
    Kuzey,
    Guney,
}
```

- Türetilebilir arayüzler: `Eq`, `Ord`, `Hash`, `Clone`, `Default`, `Show`. `Format`, `Drop`, `From`, `Error`, `Num` **türetilemez** (elle yazılır).
- `@derive` birden çok kez yazılabilir; birleştirilir: `@derive(Eq)` + `@derive(Clone)` = `@derive(Eq, Clone)`.
- `Default` yalnızca **tüm alanları `Default`** olan yapılarda ve **tek varyantlı** enumlarda türetilebilir (9.7).
- Türetilen `Show` biçimi `Ad { alan: deger, ... }` şeklindedir ve API'nin parçası sayılır (T-57: belgede görünür).

### 14.3 `@must_use`, `@noalloc` ve `@deprecated`

**`@must_use`** — sonucu kullanılmak zorunda olan fonksiyon ve türler:

```cnt
@must_use
fn kaydet(yol: StringView, veri: StringView) -> Result<(), FsError> {
    todo()
}

fn main() {
    kaydet("not.txt", "merhaba")   // UYARI: `kaydet` sonucu kullanılmadı (W0xxx)
}
```

- `@must_use` bir fonksiyona uygulanırsa çağrının dönüş değeri `let _ = ...` ile açıkça yok edilmedikçe `W0xxx` uyarısı üretilir. `Result<T, E>` ve `Option<T>` türleri 0.1'de **@must_use değildir**; yalnızca açıkça işaretlenmiş fonksiyonlar denetlenir (11.9).
- `@must_use` bir türe uygulanması **Açık soru S-34**'tür; 0.1'de yalnızca fonksiyonlarda geçerlidir (Taslak karar).
- Uyarı, hata değildir; `--deny warnings` ile hata yapılabilir.

**`@noalloc`** — öbek tahsisi yapmayan fonksiyon (plan §6.6):

```cnt
@noalloc
fn kare_adimi(fizik: inout Fizik, dt: Float) {
    for (p, v) in fizik.parcaciklar {
        p.x += v.x * dt
        p.y += v.y * dt
    }
}
```

- Kural ve tanıların tamamı **12.17**'dedir (`E0421`).
- `@noalloc` yalnızca fonksiyonlara uygulanır; metotlar (`impl` içindeki `fn`) için de geçerlidir.
- `@noalloc` bir **çağrı grafiği** denetimidir: gövdede çağrılan fonksiyonlar da `@noalloc` olmalıdır.

**`@deprecated`** — kullanımdan kaldırılmış öğe:

```cnt
@deprecated("0.3'te kaldırılacak: `eski_baglan` yerine `baglan` kullanın")
pub fn eski_baglan(adres: StringView) -> Result<(), NetHata> {
    baglan(adres)
}
```

- Argüman bir **metin değişmezidir** ve mesajda öğenin yerine ne kullanılacağı **önerilir** yazılarak belirtilir.
- `@deprecated` öğeyi kullanan her yerde `W0xxx` ("kullanımdan kaldırılmış öğe") uyarısı üretir; öğenin kendi içinde üretilmez.
- Kullanımdan kaldırma politikası: en az bir sürüm önceden duyurulur (plan §15.2, 13.9). `@deprecated` olmadan kaldırma kırıcı değişikliktir.
- `@deprecated` testlerde ve `test` bloklarında uyarı üretmez (test kodunun eski API'yi sınaması meşrudur).

### 14.4 `@fmt(ignore)`

`@fmt(ignore)` bir öğenin biçimlendiricinin (`cantle fmt`) dokunmayacağı biçimde kalmasını sağlar (plan §14.2, 02.3):

```cnt
@fmt(ignore)
const TABLO: Array<Int, 8> = [
    1,   2,   3,   4,
    5,   6,   7,   8,
]
```

- Biçimlendirici öğenin **kendi satırlarını** olduğu gibi bırakır; öğenin çevresindeki boş satırları düzenler.
- Gerekçe: elle hizalanmış tablolar, matrisler, üretilmiş kod.
- `@fmt(ignore)` bir **öneri** özniteliğidir: anlamsal etkisi yoktur, kod üretimini değiştirmez.
- Biçimlendirici hakkında genel kurallar 02.7'de (satır sonu kuralı) ve plan §14.2'dedir: tek doğru biçim, yorumlar korunur, `cantle fmt --check` CI için.

### 14.5 `@repr(c)`, `@export(...)`, `@gpu` ve `@tile`

| Öznitelik | Uygulandığı öğe | Anlamı | Sürüm |
|---|---|---|---|
| `@repr(c)` | `struct` | Alanları C ABI'sine uygun düzenler (9.8, 15.3) | 0.1 |
| `@export(c)` | `fn` | Fonksiyonu C ABI'siyle dışa açar (sembol adıyla) (15.8) | 0.1 |
| `@export(py)` | `fn`, `struct` | Fonksiyonu/türü Python köprüsüne açar (16.6) | 0.4 |
| `@export(js)` | `fn` | JavaScript/TypeScript köprüsüne açar | 0.5 |
| `@gpu` | `fn` | Fonksiyonu GPU çekirdeği olarak derler (SPIR-V) (16.3) | 0.4 |
| `@tile` | `fn` | Tensör döngüsü döşeme (tiling) ipucu (plan §9.4) | 0.5 |

```cnt
@repr(c)
pub struct Kayit {
    pub kimlik: UInt32,
    pub boyut: UInt32,
}

@export(c)
pub fn kayit_boyut() -> Int {
    std.mem.size_of::<Kayit>()
}
```

- `@export(c)` fonksiyonunun parametre ve dönüş türleri **C'de karşılığı olan türler** olmalıdır (tamsayılar, `Float`, `Bool`, `Char` (32 bit kod noktası), `@repr(c)` yapıları, ham işaretçiler); aksi hâlde `E01xx`/`E02xx`.
- `@export(c)` fonksiyonu `pub` olmak zorunda değildir; ancak `@export` dışa açılan bir sembol üretir, bu yüzden `pub` yazmak **önerilir**.
- 0.4/0.5 öznitelikleri 0.1 derleyicisinde ayrıştırılır ve "bu sürümde desteklenmiyor" (`E01xx`) tanısı verir (16.5).
- **`@repr(c)` yapıları** ile ilgili bütün kurallar (C türleri, enum kısıtı S-28, `size_of`) 9.8'dedir.

### 14.6 `test`, `bench`, `expect` ve `assert`

Testler ve benchmark'lar **dile gömülüdür** ve üretim derlemesine girmez (plan §5.7):

```cnt
test "nokta toplamı" {
    let p = Nokta(x: 1.0, y: 2.0)
    expect p.x + p.y == 3.0
}

bench "nokta oluşturma" {
    Nokta(x: 1.0, y: 2.0)
}
```

**Sözdizimi (dilbilgisi):**

```ebnf
test_item      = "test" STRING_LIT block ;
bench_item     = "bench" STRING_LIT block ;
```

| Öğe | Kural |
|---|---|
| `test "ad" { ... }` | Ad **zorunludur** ve metin değişmezidir; gövde `()` döndürür. `pub`, `@derive` gibi öznitelikler testlere uygulanmaz. |
| `bench "ad" { ... }` | Gövdenin son ifadesi ölçülen iştir (örnekte `Nokta(...)`); çalıştırıcı bu ifadeyi çok kez koşturur ve istatistik verir (medyan, p95, güven aralığı — plan §11.2, §18.2). |
| `expect kosul` / `expect kosul, mesaj` | Test içinde koşul yanlışsa test **başarısız olur** ve `mesaj` yazdırılır. Yalnızca `test` gövdesinde (ve `test` fonksiyonlarında) kullanılabilir; başka yerde `E00xx`/`E01xx`. |
| `assert(kosul: Bool)` | `std.core`'un fonksiyonu: koşul yanlışsa panikler (`11.7`). Test dışında da kullanılabilir; test içinde tercih `expect`'tir (S-40). |
| `assert_eq` benzeri yardımcılar | 0.1'de yoktur (S-40); `expect a == b` ve `assert(a == b)` yeterlidir. |

Kurallar:

- **Test izolasyonu:** her `test` bloğu ayrı bir işlev gibi derlenir; panikleyen bir test diğerlerini durdurmaz (test başarısız sayılır ve sonraki test koşar).
- **Yardımcı fonksiyonlar:** testlerin kullanacağı yardımcılar `fn` olarak yazılır; `test` blokları başka bir `test` bloğunu **çağıramaz** (adları yoktur).
- **Filtreleme:** `cantle test --filter <metin>` test adına göre süzer; `cantle test --coverage` kapsam raporu üretir; `cantle test --fuzz` fuzz hedefi koşar (plan §11.2).
- **Testlerin derlenmesi:** `cantle build` testleri derlemez; `cantle test` ve `cantle bench` paketi test yapılandırmasıyla derler. Testler `main` olmadan da çalışır (**Açık soru S-35**: kütüphane paketinde `test` için ayrı giriş noktası gerekmez — Taslak karar).
- **`expect` ve `?`:** `test` gövdesi `Result` döndürmez; `?` kullanılamaz. Hata durumunu sınamak için `match`/`if let` kullanılır ya da hata paniklenir (`11.3`, S-22).
- **Doc testleri:** `///` doküman yorumlarındaki ```` ```cnt ```` blokları `cantle doc` ve `cantle test --doc` ile derlenip çalıştırılır (14.7).
- **Özellik testi ve fuzz hedefi** 0.4'te gelir (`std.test` katmanı; plan §15.1).

### 14.7 Belge yorumları ve doc testleri

| Yorum | Anlamı |
|---|---|
| `/// metin` | Ardından gelen öğenin doküman yorumu (T-03) |
| `//! metin` | Dosyanın (modülün) doküman yorumu; dosyanın başında |

```cnt
//! Küçük vektör yardımcıları.

/// İki nokta arasındaki Öklid uzaklığını hesaplar.
///
/// # Örnek
/// ```cnt
/// let a = Nokta(x: 0.0, y: 0.0)
/// let b = Nokta(x: 3.0, y: 4.0)
/// expect uzaklik(a, b) == 5.0
/// ```
pub fn uzaklik(a: Nokta, b: Nokta) -> Float {
    todo()
}
```

- `cantle doc [--open]` doküman üretir; `@derive` ile türetilen uygulamalar belgede görünür (T-57).
- **Doc testi:** doküman yorumundaki `cnt` etiketli kod bloğu `cantle test --doc` (ve `cantle doc`) ile derlenir; `expect` içeren bloklar çalıştırılır. `ignore` veya `no_run` gibi etiketler 0.1'de **yoktur** (S-41 benzeri bir karar; Taslak karar: bloğu test edilmekten çıkarmak için ```` ```cnt,ignore ```` biçimi 0.2'de değerlendirilecek).
- Belge yorumları `#[doc]` benzeri bir öznitelikle değil, yalnızca `///` ile yazılır.

### 14.8 Öznitelik ve test özet tablosu

| Ad | Öğe | Anlam | Sürüm | Bölüm |
|---|---|---|---|---|
| `@derive(...)` | `struct`, `enum` | Standart arayüz uygulamaları üretir | 0.1 | 9.7, 14.2 |
| `@must_use` | `fn` | Sonucu kullanılmalı (uyarı) | 0.1 | 14.3, 11.9 |
| `@noalloc` | `fn` | Öbek tahsisi yasak (hata `E0421`) | 0.1 | 12.17 |
| `@deprecated("...")` | her öğe | Kullanımdan kaldırma uyarısı | 0.1 | 14.3 |
| `@fmt(ignore)` | her öğe | Biçimlendirici dokunmaz | 0.1 | 14.4 |
| `@repr(c)` | `struct` | C ABI düzeni | 0.1 | 9.8, 15.3 |
| `@export(c)` | `fn` | C sembolü olarak dışa açma | 0.1 | 15.8 |
| `@export(py)` / `@export(js)` | `fn`, `struct` | Python / JS köprüsüne açma | 0.4 / 0.5 | 16.6 |
| `@gpu` | `fn` | GPU çekirdeği | 0.4 | 16.3 |
| `@tile(...)` | `fn` | Döşeme ipucu | 0.5 | 16.4 |
| `@no_panic` | `fn` | Paniklemeyen fonksiyon | 0.5 | 16.4 |

| Test öğesi | Biçim | Sürüm |
|---|---|---|
| `test "ad" { ... }` | Dilbilgisi öğesi | 0.1 |
| `bench "ad" { ... }` | Dilbilgisi öğesi | 0.1 |
| `expect kosul [, mesaj]` | Test gövdesinde deyim | 0.1 |
| `assert(kosul)` | `std.core` fonksiyonu | 0.1 |
| `///` doc testi (`cnt` bloğu) | `cantle test --doc` | 0.1 |
| Özellik testi, fuzz hedefi | `std.test` (0.4) | 0.4 |

---

<a id="bolum-15"></a>
## 15. C FFI ve `extern "c"`

### 15.1 Genel bakış ve ilkeler

C ABI, dünyanın tek evrensel kararlı ikili arayüzüdür ve Cantle'nin **ilk köprüsüdür** (plan §16.3, 0.1). Bu bölüm, C fonksiyonlarının Cantle'den nasıl çağrıldığını, Cantle fonksiyonlarının C'ye nasıl açıldığını ve sınırın iki yanındaki güvenlik kurallarını tanımlar.

| İlke | Anlamı |
|---|---|
| **C çağrısı `unsafe`'tir** | `extern "c"` fonksiyonları yalnızca `unsafe` blok içinde çağrılır (12.16). |
| **C ABI'si açık yazılır** | C'ye geçen her yapı `@repr(c)` olmalıdır (9.8, 15.3). |
| **Ham işaretçi sınırdadır** | C işaretçileri `*T` / `*mut T`; `null` yalnızca `unsafe` içinde ve yalnızca ham işaretçi bağlamında geçerlidir (15.5). |
| **Hata kodları elle eşlenir** | C `Result` döndürmez; ince bir sarmalayıcı hata kodunu `enum` hata türüne çevirir (15.5). |
| **Sahiplik sarmalayıcının işidir** | Ham `extern "c"` bildirimi sahiplik bilmez; sarmalayıcı kimin ayırdığını/serbest bıraktığını (`Drop`, `close()`) belirler ve belgeler (plan §16.3). |
| **Üretim + elle yazım** | `cantle bind c` imzaları, `@repr(c)` yapıları, sabitleri üretir; sahiplik kararları, hata eşlemesi ve `Drop` elle yazılır. |

### 15.2 `extern "c"` blokları

```ebnf
extern_block   = [ "pub" ] "extern" STRING_LIT "{" nls { extern_fn nls } "}" ;
extern_fn      = { attribute nls } "fn" IDENT "(" [ params ] ")"
                 [ "->" return_type ] [ effect_clause ] ;
```

```cnt
extern "c" {
    fn abs(girdi: Int32) -> Int32
}

fn mutlak(x: Int32) -> Int32 {
    unsafe { abs(x) }
}
```

Kurallar:

- `extern "c"` bloğu **yalnızca bildirim** içerir: `fn` satırlarının gövdesi yoktur. Gövdeli `fn extern "c" fn ad(...) { ... }` biçimi (C'den çağrılabilir Cantle fonksiyonu) da geçerlidir ve `@export(c)` ile eşdeğerdir (15.8).
- **ABI adı** bir metin değişmezidir: `"c"` 0.1'in tek ABI'sidir. `"system"`, `"stdcall"`, `"cdecl"` gibi adlar 0.1'de **yoktur** (**Açık soru S-28**); `"c"` dışındaki her ad `E01xx`'tir.
- `extern "c"` blokları `pub` olabilir: `pub extern "c" { ... }` bloktaki bildirimleri dışa açar. Bildirimlerin kendi başına `pub` yazılmaz.
- **Çağrı `unsafe` gerektirir:** `abs(x)` çağrısı `unsafe { abs(x) }` olmadan `E03xx`/`E01xx` ("güvensiz çağrı") hatasıdır.
- **Parametre türleri:** C'de karşılığı olan türler (15.3). `String`, `List`, `Map`, `Option`, `Result`, `enum`, kapanışlar, `Box` gibi Cantle türleri C'ye geçemez (`E02xx`).
- **Dönüş türü:** `()` (C `void`), tamsayılar, `Float`/`Float32`, `Bool`, ham işaretçiler, `@repr(c)` yapıları (C'de yapı döndürme ABI'ye bağlıdır; 0.1 taslağında yalnızca 16 bayta kadar yapılar desteklenir, S-28).
- **Ad çakışması:** iki `extern "c"` bloğunda aynı adla fonksiyon bildirimi `E00xx`'tir; `as` ile takma ad verilemez (0.1'de `extern` bildirimlerinde `as` yoktur; farklı adlar kullanın).
- **Bağlama (linking):** kütüphane `Cantle.toml`'daki `[dependencies]` girdisiyle (`source = "c"`, `headers = ...`) ya da `--link` seçeneğiyle bildirilir (plan §14.1). Eksik sembol bağlama zamanında hatadır.

### 15.3 C türleri, `CStr` ve `@repr(c)` veri düzeni

| C türü | Cantle türü | Not |
|---|---|---|
| `int`, `long`, `short`, `char` (tamsayı) | `c_int`, `c_long`, `c_short`, `c_char` | Platform genişliği C'ye uyar; sabit genişlik için `Int32`, `Int64` vb. |
| `unsigned int` ... | `c_uint`, `c_ulong`, `c_ushort`, `c_uchar` | |
| `size_t`, `ssize_t`, `ptrdiff_t` | `c_size`, `c_ssize`, `c_ptrdiff` | |
| `float`, `double` | `Float32`, `Float` | `Float` = 64 bit (4.3) |
| `_Bool` | `Bool` | 1 bayt |
| `char32_t` / kod noktası | `Char` | 4 bayt (T-18) |
| `void` | `()` | Yalnızca dönüş türü |
| `void*` | `*mut c_void` / `*c_void` | `c_void` opak türdür |
| `char*` (C dizesi) | `CStr` (salt-okunur), `*mut c_char` (yazılabilir) | `CStr` NUL ile biten, sahiplik vermeyen görünüm |
| `struct` | `@repr(c) struct` | 9.8 |
| fonksiyon işaretçisi | `extern "c" fn(...) -> ...` | 15.4 |
| `enum` (C) | `c_int` sabitleri (`const`) | 0.1'de `@repr(c) enum` yoktur (S-28) |

**`CStr`:** NUL ile biten bir bayt dizisine **sahip olmayan** görünümdür; `String`/`StringView`'den `to_cstr()` ile üretilir (`std.mem` / `std.core`), `to_string()` ile Cantle `String`'ine çevrilir (tahsis yapar, geçersiz UTF-8'de `Result` döner: `to_string() -> Result<String, Utf8Hata>`).

```cnt
extern "c" {
    fn puts(metin: CStr) -> c_int
}

fn yazdir(metin: StringView) {
    unsafe {
        // Gerekçe: `to_cstr()` NUL ile biten geçici bir tampon üretir; çağrı süresince geçerlidir.
        puts(metin.to_cstr())
    }
}
```

Kurallar:

- `to_cstr()` bir **geçici** üretir; `CStr` bir değişkende saklanamaz (sahiplik yoktur, 12.11).
- `CStr` içinde iç NUL (`\0`) bulunamaz; `to_cstr()` iç NUL'de panikler.
- `@repr(c)` yapıları C'ye doğrudan geçirilebilir; `@repr(c)` olmayan yapılar geçemez (`E02xx`).
- `@repr(c)` yapılarının alanları yalnızca C'de karşılığı olan türler olabilir (9.8).

### 15.4 Fonksiyon işaretçileri ve geri çağrılar

C'nin fonksiyon işaretçileri `extern "c" fn(...) -> ...` türündedir (4.10):

```cnt
extern "c" {
    fn qsort(taban: *mut c_void, adet: c_size, boyut: c_size,
             karsilastir: extern "c" fn(*c_void, *c_void) -> c_int)
}

extern "c" fn sayi_karsilastir(a: *c_void, b: *c_void) -> c_int {
    unsafe {
        // Gerekçe: `qsort` bu geri çağrıyı `*c_int` dizisi için çağırır.
        let x: *c_int = transmute(a)
        let y: *c_int = transmute(b)
        if *x < *y { -1 } else if *x > *y { 1 } else { 0 }
    }
}
```

Kurallar:

- `extern "c" fn(...)` türü **yalnızca** `extern "c" fn` öğeleri, `@export(c)` fonksiyonları ve `extern "c"` bloğundaki bildirimlerden oluşur; sıradan `fn(...)` bu türe dönüşmez (`E02xx`).
- C geri çağrıları `unsafe` içinde **paniklememelidir**: `extern "c" fn` gövdesinden panik kaçması tanımsız davranıştır (panik C yığınından geçemez; 0.1'de süreç durdurulur, Taslak karar; S-27).
- Yakalayan kapanışlar C'ye geçirilemez; bağlam taşımak için `*mut c_void` "kullanıcı verisi" parametresi kullanılır.
- `as` işleci 0.1'de **yoktur** (**Açık soru S-09**); işaretçi türleri arası dönüşüm `unsafe` içinde `transmute` ile yapılır (yukarıdaki örnekte olduğu gibi; `transmute::<*c_void, *c_int>(a)` turbofish biçimi de geçerlidir, T-60).

### 15.5 Hata kodları, `errno` ve `null`

C fonksiyonları `Result` döndürmez; hata kodları, `errno` veya boş işaretçi (`null`) ile bildirir (11.10). Sarmalayıcı bu sözleşmeyi Cantle'ye çevirir:

| C kalıbı | Sarmalayıcı |
|---|---|
| `int` dönüş, `0` = başarı | `if kod != 0 { return Err(Hata { kod }) }` |
| `NULL` dönüş | `if p.is_null() { return Err(...) }`; başarıda `Some`/değer |
| `errno` | `let e = std.io.errno()` (taslak ad) ve `Err` üretimi |
| çıktı parametresi (`*mut T`) | `var deger: T = ...` ve `&mut deger` (15.7) |
| `size_t` uzunluk dönüşü | `c_size` → `Int` dönüşümü `try_to_int()` (T-17) ile denetlenir |

Kurallar:

- **`null`** yalnızca `unsafe` içinde ve yalnızca ham işaretçi bağlamında geçerlidir (`let p: *mut sqlite3 = null`); güvenli kodda `null` yoktur (plan §5.3: "null yoktur"; `Option` vardır).
- `is_null()` ham işaretçi metodudur; `Option` dönüşümü sarmalayıcının işidir.
- Hata türü `Error` arayüzünü uygulayabilir (11.6) ve `?` ile üst katmana aktarılabilir (11.3).

### 15.6 Köprü üretimi: `cantle bind c`

```text
cantle bind c --header sqlite3.h --library sqlite3
```

Plan §16.3'teki örnek (basitleştirilmiş; sarmalayıcı iskeleti üreticiden, gövde elle):

```cnt
// üretilen bildirimler (basitleştirilmiş)
extern "c" {
    fn sqlite3_open(filename: CStr, db: *mut *mut sqlite3) -> c_int
    fn sqlite3_close(db: *mut sqlite3) -> c_int
    fn sqlite3_exec(db: *mut sqlite3, sql: CStr, cb: c_void, arg: c_void, err: *mut CStr) -> c_int
}

// güvenli sarmalayıcı (iskelet üreticiden, gövde elle)
pub struct Veritabani { ham: *mut sqlite3 }

pub struct SqliteHata { kod: c_int }

impl Veritabani {
    pub fn ac(yol: String) -> Result<Veritabani, SqliteHata> {
        var ham: *mut sqlite3 = null
        let kod = unsafe { sqlite3_open(yol.to_cstr(), &mut ham) }
        if kod != 0 { return Err(SqliteHata { kod }) }
        Ok(Veritabani { ham })
    }
}

impl Drop for Veritabani {
    fn drop(inout self) { unsafe { sqlite3_close(self.ham) } }
}
```

Notlar:

- Plan örneğindeki `SqliteHata(kod)` yazımı **demet yapısı** (tuple struct) ima eder; demet yapıları 0.1 dilbilgisinde yoktur (**Açık soru S-14**). Bu belge tek alanlı normal yapıyı (`SqliteHata { kod }`) kullanır.
- **Üretilen:** `extern "c"` imzaları, `@repr(c)` yapıları, sabitler, enum değerleri. **Elle yazılan:** sahiplik kararları, hata eşlemesi, `Drop`.
- `cantle bind c` 0.1'de `libclang` tabanlıdır; başlık dosyalarındaki makrolar çağrılamaz (sabitler ayrıştırılır), değişken argümanlı (`printf` tarzı) fonksiyonlar sınırlı desteklenir, bit alanları (bitfields) sarmalayıcı gerektirir.
- **Derleme:** sistem C derleyicisi (MSVC, clang, gcc) veya satıcılı kaynaklar kullanılır; Windows'ta MSVC Build Tools gerekir (kurulum sihirbazı denetler).
- `setjmp`/`longjmp` Cantle yığın çerçeveleri üzerinden **yasaktır**.

### 15.7 Sahiplik, bellek ve yaşam süresi kuralları

| Kim ayırır | Kim serbest bırakır | Kalıp |
|---|---|---|
| C (`sqlite3_open`) | C (`sqlite3_close`) | Sarmalayıcı yapı `Drop` uygular; işaretçi `pub` olmayan alanda saklanır |
| Cantle (`Box`, `String`) | Cantle | C'ye yalnızca çağrı süresince ödünç verilir: `veri.as_ptr()` / `veri.as_mut_ptr()` (taslak adlar) |
| C ayırır, Cantle serbest bırakır | `free` sarmalayıcısı | `Drop` içinde `unsafe { free(p) }` |
| C geri çağrısına verilen Cantle nesnesi | Çağrı süresi | `*mut c_void` yalnızca çağrı süresince geçerli; saklanamaz |

Kurallar:

- **Ödünç verilen tampon:** `String`/`List` verisinin C'ye verilen işaretçisi, koleksiyon büyüdüğünde veya değiştiğinde **geçersizleşir**; C çağrısı süresince koleksiyonu değiştirmek `unsafe` gerekçesiyle yasaklanır (derleyici ödünç denetimiyle engeller: `as_ptr()` ödünç döndürür, 12.9).
- **C çağrısı dönene kadar** verilen işaretçiler geçerlidir; C'nin işaretçiyi saklaması sarmalayıcının belgelemesi gereken bir sözleşmedir.
- **`Drop` sırası:** sarmalayıcı yapının `drop` metodu `inout self` alır ve C kaynağını serbest bırakır; alan yapıları kendi `Drop`'larını çalıştırır (12.15).
- **Sızıntı:** `Drop` uygulamayan sarmalayıcı sızıntı üretir; `cantle lint` `Drop`'suz ham işaretçi alanı taşıyan `pub` yapılar için uyarı verir (Taslak karar).

### 15.8 Cantle fonksiyonlarını C'ye açma

```cnt
@export(c)
pub fn toplam(a: Int32, b: Int32) -> Int32 {
    a + b
}
```

- `@export(c)` fonksiyonun **C ABI'siyle** bir sembol üretir (`toplam`); C başlığı bu bildirimle elle yazılır veya `cantle bind c --export` ile üretilir (taslak).
- Parametre ve dönüş türleri C'de karşılığı olan türler olmalıdır (15.3).
- `@export(c)` fonksiyonları **paniklememelidir**: panik C yığınından geçemez (15.4); 0.1'de süreç durdurulur.
- Gövdeli `pub extern "c" fn toplam(a: Int32, b: Int32) -> Int32 { ... }` biçimi de geçerlidir ve `@export(c)` ile eşdeğerdir (dilbilgisi `fn_item` içindeki `extern "c"`).
- C'den çağrılan Cantle fonksiyonu `unsafe` değildir; ancak C tarafından gelen ham işaretçileri kullanacaksa `unsafe` blok gerekir.

### 15.9 Sınırlar ve güvenlik

- **C makroları çağrılamaz** (sabitler ayrıştırılır); değişken argümanlı fonksiyonlar sınırlıdır; bit alanları sarmalayıcı gerektirir; `setjmp`/`longjmp` yasaktır (plan §16.3).
- **`unsafe` gerekçesi:** her FFI çağrısı `unsafe` blokta olduğundan gerekçe yorumu zorunludur (12.16, `L0xxx`).
- **Cantle Miri (0.3):** FFI sınırları Miri ile denetlenemez; bu yüzden `unsafe` içeren kütüphaneler CI'da Miri'den **ve** sanitizer'lardan geçer (`cantle test --sanitizer=address|thread|undefined`, 0.2; plan §14.4).
- **Güvenlik hedefi:** ekosistemde `unsafe` kullanan paketlerin oranı %5'in altında; C köprüsü bu bütçenin büyük kısmını oluşturur, bu yüzden sarmalayıcılar ince tutulur ve güvenli API sunar (plan §6.7).
- **Yabancı kaynak paketleri:** `Cantle.toml`'daki `source = "c"` girdisi başlık dosyasını ve sürümü sabitler; `Cantle.lock` sha256 özetini taşır (13.5).
- **Diğer köprüler:** C++ (0.2), Python (0.4), JavaScript (0.2/0.5), WASM Component Model (0.4) ayrıntıları 16.6'dadır.

---

<a id="bolum-16"></a>
## 16. Sürüm 0.1 Dışı ve İleri Sürüm Özellikleri

### 16.1 Genel bakış ve sürüm işaretleri

Cantle 0.1 "Kıvılcım" bilinçli olarak **küçük** bir dildir. Bu bölüm, 0.1'de bulunmayan ama dilbilgisinde yeri **rezerve edilmiş** özellikleri özetler: yazım biçimleri, hangi sürümde gelecekleri ve 0.1 derleyicisinin bu yapılar karşısında ne yapacağı.

| Özellik | Yazım | Sürüm | Bölüm |
|---|---|---|---|
| Bölge tahsisi | `region g { ... }`, `Arena<T>`, `Id<T>` | 0.2 | 12.14, 16.4 |
| Dinamik arayüz | `any Arayüz` | 0.2 | 4.14, 16.4 |
| C++ köprüsü | `cantle bind cpp` | 0.2 | 16.6 |
| Tarayıcı hedefi / JS köprüsü | `extern "js"`, `cantle bind js` | 0.2 | 16.6 |
| `async`/`await`, aktörler, `Send`/`Sync`, `Mutex`, `Task`, `Channel` | `async fn`, `actor`, `await` | 0.3 | 16.2 |
| İlişkili türler | `interface` içinde `type Oge` | 0.3 | 4.19 |
| `block { }`, `par for ... reduce` | — | 0.3 | 16.2 |
| Tensörler, `grad` efekti, `@gpu`, `Tensor<...>` | `Tensor<Float32, [M, N]>`, `with grad` | 0.4 | 16.3 |
| Python köprüsü, `with py` | `py.import(...)`, `@export(py)` | 0.4 | 16.6 |
| WASM Component Model | `cantle add wasm:...` | 0.4 | 16.6 |
| Cantle UI, `no_std` modu, `@tile`, `Float8`, `Layout` | `Column(...) { ... }` (trailing lambda) | 0.5 | 16.4 |
| Oyun ECS, `@hot`, JVM/.NET köprüleri | `dunya.query(...)` | 0.6 | 16.4 |
| Mobil hedefler | `--target aarch64-apple-ios` vb. | 0.7 | 16.7 |

**Rezerve sözcükler (T-01):** 0.1 dilbilgisi ileri sürüm anahtar sözcüklerini (`any`, `region`, `actor`, `async`, `await`, `with`, `par`, `reduce`) **rezerve eder**: bu sözcükler 0.1'de tanımlayıcı olarak kullanılamaz (`E00xx`); 0.1 derleyicisi bu yapıları sözdizimsel olarak tanır ve 16.5'teki "bu sürümde desteklenmiyor" tanısını üretir. Gerekçe: ileri sürümlerin dilbilgisini 0.1 ile çakışmadan ekleyebilmek.

Bu bölümdeki bütün kod parçaları **tasarım taslağıdır**; 0.1 derleyicisi bunları derlemez.

### 16.2 Efektler ve eşzamanlılık [0.3]

**Efektler** (plan §7.3): bir fonksiyonun hangi yetenekleri kullandığını imzasında gösteren `with` cümlesi.

```ebnf
effect_clause  = "with" effect_name { "+" effect_name } ;
```

```cnt
fn kaydet(yol: String, veri: List<u8>) -> Result<(), FsError> with io {
    todo()
}

fn egitim_kaybi<B: Nat>(model: Net, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Float32 with grad {
    todo()
}
```

| Efekt | Anlamı | Sürüm |
|---|---|---|
| `io` | Dosya/ağ gibi dış dünya erişimi (test edilebilirlik için) | 0.5'te değerlendirilecek |
| `async` | Fonksiyon askıya alınabilir (`await` içerir) | 0.3 |
| `grad` | Fonksiyon türevlenebilir işlemlerden oluşur; `grad(f)` ile türevi alınabilir | 0.4 |
| `py` | Python yorumlayıcısına erişim (16.6) | 0.4 |

Kurallar (plan §7.3):

- Efektler **çıkarılır ve yazılır**: `async` bir fonksiyonu çağıran fonksiyon da `async` olur; bunu elle yazmak zorunda değilsiniz, araç imzada gösterir. Genel (public) API'lerde açıkça yazmak **zorunludur** (sözleşme okunabilirliği).
- `@noalloc` bir efekt değil, **özniteliktir**: efektler "ne yapabilirsin", öznitelikler "neyi yapamayacağını kanıtlıyorsun"dur (plan §7.3).
- **0.1'de efekt yoktur:** `with` cümlesi 0.1 derleyicisinde ayrıştırılır ve `E01xx` verir (16.5).

**Görevler, `async`/`await` ve aktörler [0.3]** (plan §8):

```cnt
actor Sayac {
    var deger: Int = 0
    fn artir() { deger += 1 }          // mesaj: hemen döner
    fn oku() -> Int { deger }          // yanıt ister
}

async fn main() {
    let s = Sayac()
    s.artir()                          // mesaj gönder
    s.artir()
    let sonuc = await s.oku()          // yanıtı bekle
    std.io.print("sayaç: {sonuc}")
}
```

| Kavram | Kural |
|---|---|
| `async fn` | Çağrısı **görev** (task) başlatır; `await` sonucu bekler. M:N zamanlayıcı (plan §8.1). |
| `actor` | Durum aktörün içindedir; yalnızca mesajlarla erişilir; aktör başına FIFO mesaj sırası vardır. Aktör metodu çağrısı bir **mesajdır**. |
| `Task` | Yapılandırılmış eşzamanlılık: `Task.all`, `Task.race`, `Task.any`. Görevler kapsamdan kaçamaz; kapsam bitmeden tümü biter veya iptal edilir. |
| `Channel<T>` | Görevler arası tipli kanal (`send`, `recv`); `T: Send` olmalıdır. |
| `Send` | Aktörler arasında geçen her değer `Send` olmalıdır: değer türü kopyası, `Box<T>`, `sink` ile devir ya da `Shared<T>` (değişmez, atomik sayaçlı). |
| `par for ... reduce` | Bağımsız yinelemelerin paralel yürütülmesi ve indirgeme: `par for x in xs reduce s += x`. |
| `block { ... }` | İçindeki senkron G/Ç çağrılarını ayrı iş parçacığına taşır; zamanlayıcı bloke olmaz. |
| İptal | `await` noktalarında denetlenir; yapılandırılmış kapsam sayesinde otomatik yayılır. |

**Renk sorunu (plan §8.4):** `async` bir efekt olduğu için "renk" vardır ama **elle boyanmaz**: çağıran otomatik `async` olur, senkron fonksiyonlar her yerden çağrılabilir kalır.

**Veri yarışı yoktur (plan §8.2):** paylaşılan değiştirilebilir durum yoktur; durum ya aktörün içindedir ya `Mutex`/`RwLock`/`Atomic` ile korunur (12.18). Pony'nin referans yetenekleri alınmaz; üç kavram öğretilir: **kopyala** (değer), **devret** (`Box`/`sink`), **paylaş** (`Shared`, değişmez).

### 16.3 Tensörler, `grad` ve GPU [0.4]

**Tensörler ve biçim türleri** (plan §9.2):

```cnt
let x: Tensor<Float32, [128, 784]> = Tensor.zeros()
let w: Tensor<Float32, [784, 10]>  = Tensor.randn(seed: 0)
let y = x.matmul(w)                 // Tensor<Float32, [128, 10]> — biçim derlemede denetlendi
// let z = x.matmul(x)              // HATA: [128, 784] × [128, 784] uyumsuz (E0501)
```

| Kavram | Kural |
|---|---|
| Veri türleri (dtype) | `Float32`, `Float16`, `BFloat16`, `Float8` (0.5), `Int8`, `Int32`, `Int64`, `Bool` |
| Biçimler | Sabit boyutlar `[128, 784]`; sembolik boyutlar `B` (generik `B: Nat`); dinamik boyutlar `?` (çalışma zamanı denetimi) |
| Görünüm / sahip | `TensorView<Float32, [M, N]>` kopyasız dilim; `Tensor` sahiptir |
| Cihaz | `Tensor<Float32, [M, N], Gpu>` (0.4) veya çalışma zamanında `x.to(Gpu(0))`; cihaz türde taşınır, CPU↔GPU kopyası açıkça yazılır |
| Bellek düzeni | Satır öncelikli (row-major) varsayılan; `Layout` parametresi (strided, NHWC) 0.5'te |
| Biçim denetimi | Biçim uyuşmazlığı **derleme zamanında** `E0501` ile yakalanır (17.3) |

**Otomatik türev — `grad` efekti** (plan §9.3):

```cnt
fn kayip<B: Nat>(model: Net, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Float32 with grad {
    let logits = model.forward(x)
    cross_entropy(logits, y)
}

fn egit() {
    var model = Net.init(seed: 42)
    let opt = Adam.new(&model, lr: 1e-3)
    for adim in 0..<2000 {
        let (xb, yb) = mnist.next_batch(64)
        let (k, grads) = grad(kayip)(model, xb, yb)   // ileri + geri yayılım
        opt.step(&model, grads)
        if adim % 100 == 0 { std.io.print("adım {adim}: kayıp {k}") }
    }
}
```

- `with grad` fonksiyonunda yalnızca **türevlenebilir işlemler** (tensör aritmetiği, `matmul`, `relu`, `softmax`, `cross_entropy`...) ve saf kontrol akışı olabilir; `print`, dosya, rastgelelik, `unsafe` **derleyici tarafından reddedilir** (plan §9.3).
- `grad(f)` geri yayılım (reverse-mode) türevini üretir; `grad(grad(f))` (Hessian) 0.5'te.
- `@derivative(of: fn)` ile özel türev elle yazılabilir; `@no_grad` bloğu gradyan kaydını kapatır (0.5).

**GPU çekirdekleri — `@gpu`** (plan §9.5):

```cnt
@gpu
fn matmul_add<const M: Nat, const K: Nat, const N: Nat>(
    a: Tensor<Float32, [M, K]>,
    b: Tensor<Float32, [K, N]>,
    c: Tensor<Float32, [M, N]>,
) -> Tensor<Float32, [M, N]> {
    par for i in 0..<M, j in 0..<N {
        var acc = 0.0
        for k in 0..<K { acc += a[i, k] * b[k, j] }
        c[i, j] + acc
    }
}
```

- İlk GPU hedefi 0.4'te **SPIR-V compute** (Vulkan, WebGPU; Metal'e çeviriyle); CUDA/HIP 0.5'te.
- `@gpu` fonksiyonlar içinde ham işaretçi yoktur, yalnızca tensör görünümleri vardır.
- `@gpu` fonksiyonlar CPU'da da derlenip çalıştırılabilir (birim test için).
- `par for` 0.3'te CPU'da (paralel yineleme), 0.4'te GPU'da kullanılır; `@tile` döşeme ipucu 0.5'tedir (plan §9.4).

### 16.4 Diğer ileri sürüm özellikleri

**`any` — dinamik arayüz [0.2]:** `any Arayüz` türü, farklı somut türleri tek bir arayüz üzerinden taşır (4.14). `any` sınırları **Açık soru S-24**'tür; 0.2'de `any Arayüz` bir `interface` adıyla kullanılır, `any` tek başına (herhangi bir tür) yoktur (Taslak karar).

**Oyun ECS ve `query` [0.6]** (plan §10.2):

```cnt
use game.*

struct Position { x: Float, y: Float }
struct Velocity { x: Float, y: Float }

@noalloc
fn hareket(dunya: inout World, dt: Float) {
    for (p, v) in dunya.query(inout Position, let Velocity) {
        p.x += v.x * dt
        p.y += v.y * dt
    }
}
```

- `dunya.query(inout Position, let Velocity)` çağrısındaki `inout`/`let` **özel bir sözdizimidir** (0.1 dilbilgisinde yoktur; **Açık soru S-16**: yineleme bağlama modu). ECS arketip tabanlıdır, bileşenler yapısal dizilerde (SoA) tutulur ve `query` önbellek dostu dilimler döndürür; `@noalloc`'tur.
- `Entity` jenerasyonlu bir tutamaçtır; `region`/arena ile sahne verisi kare veya sahne sonunda toplu serbest bırakılabilir (12.14).
- `@hot` (0.3'te araç zinciri, 0.6'da oyun katmanı) sıcak yeniden yükleme işaretidir.

**Cantle UI ve `borrow self` [0.5]** (plan §12.3):

```cnt
use ui.*

struct Sayac {
    adet: Signal<Int> = signal(0)
}

impl Sayac {
    fn gorunum(borrow self) -> Node {
        Column(gap: 12, padding: 16, style: .kart) {
            Text("Sayaç: {self.adet.value}", style: .baslik)
            Row(gap: 8) {
                Button("−", on_click: || self.adet.update(|n| n - 1))
                Button("+", on_click: || self.adet.update(|n| n + 1))
            }
        }
    }
}
```

- `borrow self` alıcısı 0.1'de **etkindir** ve `self` ile eşdeğerdir (T-31, 6.5; Açık soru S-02); UI'ın 0.5'teki bu yazımı bugün de geçerlidir. UI taslağındaki `Signal`, `Node`, `Column`, `Button` türleri `cantle-ui` paketindedir (0.5).
- `Column(gap: 12) { ... }` özel bir makro değildir: son parametresi kapanış olan fonksiyon çağrısıdır (trailing lambda).
- Arayüz ağacı `Arena<Node>` + `Id<Node>` (12.14) ile GC'siz kurulur; kararlı durumda çizim ve düzen yolları `@noalloc`'tur (plan §12.2).

**Sözleşmeler ve `@no_panic` [0.5]** (plan §7.4):

| Özellik | Yazım | Anlamı |
|---|---|---|
| Ön koşul | `requires kosul` | Fonksiyon girişinde doğru olmalı; hata ayıklamada denetlenir, `--release` ile kapatılır |
| Son koşul | `ensures kosul` | Çıkışta doğru olmalı |
| Değişmez | `invariant kosul` | Yapı değişmezi |
| Paniksizlik | `@no_panic` | Fonksiyon ve çağırdıkları panikleyemez (0.5) |
| `no_std` modu | `@no_std` / profil | `core` + `alloc` ile gömülü ve çekirdek kodu (0.5) |

- `requires`/`ensures`/`invariant` 0.1 dilbilgisinde yoktur; 0.5'te gelir. `@no_panic` `@noalloc`'un kardeşidir: `@noalloc` "tahsis yok", `@no_panic` "panik yok" der (12.17).

### 16.5 0.1 derleyicisinin davranışı: "bu sürümde desteklenmiyor" tanısı

0.1 derleyicisi ileri sürüm yapılarını **ayrıştırır** ama **reddeder**: sözdizimi hatası değil, sürüm tanısı verir. Tanı kodu `E01xx` ailesindendir (17.2).

```text
hata[E0104]: `region` bloğu bu sürümde (0.1) desteklenmiyor
  --> src/grafik.cnt:4:5
   |
 4 |     region g {
   |     ^^^^^^^^ bu yapı 0.2 sürümünde gelecek
   |
yardım: 0.1'de `Shared<T>` + `Weak<T>` (12.12) ya da `Box<T>` (12.13) kullanın
```

| Yapı | Tanı | Öneri |
|---|---|---|
| `region g { ... }`, `Arena`, `Id` | `E0104` | `Shared<T>`/`Weak<T>`, `Box<T>` |
| `any Arayüz` | `E0105` | Somut tür ya da generik `T: Arayüz` |
| `async fn`, `await`, `actor`, `Task`, `Channel` | `E0101` | 0.3'e kadar senkron kod |
| `with io` / `with grad` / `with py` | `E0102` | Efekt cümlesini kaldırın |
| `Tensor<...>`, `grad(...)`, `@gpu` | `E0103` | 0.4'e kadar dizi/döngü |
| `@no_panic`, `requires`/`ensures`/`invariant`, `no_std` | `E0106` | 0.5'e kadar elle denetim |
| `par for ... reduce`, `block { }` | `E0107` | 0.3'e kadar `for` |
| `mod` içinde `type Oge` (ilişkili tür) | `E0108` | 0.3'e kadar generik parametre (4.19) |
| `extern "js"`, `@export(py)`, `@tile` | `E0109` | Köprü/öznitelik o sürümde gelir |

- **Rezerve sözcük:** `any`, `region`, `actor`, `async`, `await`, `with`, `par`, `reduce` 0.1'de tanımlayıcı olarak kullanılamaz; kullanımı `E00xx`'tir (T-01).
- **Öznitelik:** tanınmayan öznitelik `E01xx`'tir (14.1); ileri sürüm öznitelikleri (`@gpu`, `@export(py)`, `@tile`, `@no_panic`) 0.1'de bu aileden tanı alır.
- Tanı kodu numaraları (`E0101`…`E0109`) **taslaktır**; 17. bölümdeki şema uyarınca 0.1 yayımında sabitlenir.

### 16.6 Cantle Bridge: tek ekosistem, çok kaynak

Plan §16'nın ilkesi: **tek kapı, çok kaynak.** `cantle add numpy --from pypi`, `cantle add sqlite --from c`, `cantle add lodash --from npm` hepsi aynı komuttur; farkı `--from` ve köprü türüdür.

| Köprü | Sürüm | Nasıl |
|---|---|---|
| **C** | 0.1 | `extern "c"`, `@repr(c)`, `cantle bind c` (15. bölüm) |
| **C++** | 0.2 | İnce `extern "C"` shim + opak tutamaçlar; 0.4'te `libclang` tabanlı `cantle bind cpp` iskeleti |
| **JavaScript (tarayıcı)** | 0.2 | `extern "js"`, `cantle bind js`; dizeler/diziler doğrusal bellekte; `Promise` ↔ `async`; `JsValue` opak tutamaç |
| **WASM Component Model** | 0.4 | WIT arayüzleri; `cantle add wasm:...`; wasmtime ile kum havuzu |
| **Python** | 0.4 | Gömülü CPython; `with py`, `py.import(...)`, `Py<Module>`; DLPack ile tensörler kopyasız geçer |
| **JavaScript (Node.js)** | 0.5 | N-API (kararlı ABI) ile `.node` eklentisi; `cantle build --node` |
| **Rust, JVM, .NET** | 0.6 | C ABI üzerinden sarmalayıcı; JNI / .NET host |

**Python köprüsü örneği [0.4]** (plan §16.5):

```cnt
use py.*

fn numpy_ortalamasi(x: List<Float>) -> Result<Float, PyError> with py {
    let np = py.import("numpy")?
    let dizi = np.call("array", [x])?
    let ortalama = dizi.attr("mean")?.call([])?
    ortalama.as_f64()
}
```

Kurallar (plan §16.5, §16.6, §16.7):

- Python/JS nesneleri Cantle'nin bellek modelinde **değildir**: `Py<...>` ve `JsValue` opak tutamaçlardır, sahiplikleri köprü tarafından yönetilir; Python'un GIL'i ve JS'in GC'si geçerlidir.
- **Tipler en iyi çabadır:** `cantle bind js` `.d.ts` dosyasından Cantle imzaları üretir; TypeScript tipleri çalışma zamanında yoktur.
- **Bedeller dürüstçe belgelenir:** çağrı başına ~50–200 ns (JS); tarayıcıda DOM'a her erişim sınır geçişidir, sıcak döngüde toplu güncelleme gerekir (plan §16.6).
- **Yabancı paketler** `Cantle.toml`'da `source = "pypi" | "npm" | "crates" | "c" | "wasm"` ile bildirilir; `Cantle.lock` köprü türünü ve sha256 özetini taşır (13.5).

### 16.7 Yol haritası ve kararlılık

Plan §19.1'in fazları (bu belgenin sürüm işaretleriyle aynı):

| Sürüm | Ad | Ana çıktı |
|---|---|---|
| **0.1** | Kıvılcım | Dil çekirdeği, GC'siz bellek modeli, LLVM, C FFI, CLI, LSP-min, std-core, 3 işletim sistemi |
| 0.2–0.3 | Araçlar | `region`, `any`, wasm, paket yöneticisi + kayıt defteri alfa, tam LSP, hata ayıklayıcı, REPL, C++ shim, async/aktörler (0.3), playground |
| 0.4 | AI | Tensörler, `grad`, `cantle-ml`, GPU (SPIR-V), Python köprüsü, ONNX/DLPack, WASM Component |
| 0.5 | Cantle UI | Masaüstü UI (3 OS), 25 widget, sıcak yeniden yükleme, denetçi, erişilebilirlik temeli |
| 0.6 | Oyun | ECS, 2D render, ses, varlık boru hattı, sıcak yeniden yükleme, örnek oyun |
| 0.7–1.0 | Olgunluk | Mobil (0.7), JVM/.NET köprüleri, dil referansı 1.0, edition, kararlılık, güvenlik denetimi |

- **0.1 çıkış kriterleri** (plan §19.1): 150+ uyumluluk testi, 6 benchmark, n-body'de Rust'ın %20'si içinde hız, 0.1.0 sürümü, 24 saat fuzz'ta 0 panik.
- **Kararlılık:** 1.0'dan sonra kırıcı değişiklik yoktur; kırıcı değişiklik yalnızca yeni edition'da gelir; kullanımdan kaldırma en az bir sürüm önceden duyurulur (plan §15.2, 21.4).
- **Bu belge bir taslaktır:** 16. bölümdeki tasarım taslakları 0.1 yayımına kadar RFC süreciyle değişebilir (1.2).

---

<a id="bolum-17"></a>
## 17. Tanı Kodu Şeması — Taslak

### 17.1 Tanı biçimi ve ilkeler

Plan §13.4: her tanı bir koddan (`E0xxx` hata, `W0xxx` uyarı, `L0xxx` lint) türetilir; `cantle --explain E0421` açıklamayı, örneği ve yanlış/doğru kodu gösterir. Tanılar **üç parçalıdır**: **ne oldu**, **neden oldu**, **ne yapabilirsin**. Hedef, Rust'ın tanı kalitesidir; bu, 0.1'den itibaren "tanı testleri" (golden tests) ile sabitlenir.

```text
hata[E0310]: `p` ödünç olarak döndürülemez; kapsamından daha uzun yaşıyor
  --> src/main.cnt:3:5
   |
 3 |     p
   |     ^ `p` bu kapsamın sonunda yok edilecek
   |
yardım: değeri kopyalayarak döndür (`p.clone()`) ya da `p`'yi kapsamın dışında tanımla
```

Biçim kuralları:

| Öğe | Kural |
|---|---|
| Başlık | `hata[KOD]: <ne oldu>` — tek satır, noktalı virgülle ayrılmış ikinci cümle **neden**'i verir |
| Konum | `--> dosya:satır:sütun` (1 tabanlı); dosya yolu çalışma dizinine göre |
| Kaynak | Satır numarası, `\|` çizgisi, kaynak satırı, `^` işaretçisi ve altında kısa açıklama |
| Yardım | `yardım: <ne yapabilirsin>` — en fazla bir satır; birden çok öneri `ya da` ile |
| Not | `not: ...` — ek bağlam (ör. "ödünç burada başladı") |
| Uyarı | `uyarı[W0xxx]: ...` — aynı biçim |
| Lint | `lint[L0xxx]: ...` — `cantle lint` çıktısında |
| Çıktı | İnsan-okur (renkli, hizalı) veya `--json` (editör/CI) |
| Sıra | Tanılar **belirlenimli** sıradadır (dosya, satır, sütun, kod); paralel derlemede de değişmez (plan §13.3) |

İlkeler:

- **Kod kararlıdır:** bir tanı kodu bir kez anlam kazanır ve anlamı değişmez; kaldırılan tanının kodu **yeniden kullanılmaz**.
- **Kod taslaktır:** bu bölümdeki numaralar 0.1 yayımına kadar değişebilir; yayımda sabitlenir ve `cantle --explain` açıklamaları belgeye bağlanır.
- **Hata kurtarma:** ayrıştırıcı hatalı kodda bile anlamlı CST üretir; bir hatadan sonra onlarca yanlış hata yerine bir hataya odaklanılır (plan §13.3).
- **Yardım zorunludur:** her hata için uygulanabilir bir `yardım:` satırı yazılır (olabildiğince); "geçersiz sözdizimi" gibi boş yardımlar kabul edilmez.

### 17.2 Kod aileleri

Kod biçimi `E0xxx`/`W0xxx`/`L0xxx`'tir: ilk iki hane **aile** (alt sistem), son iki hane aile içi sıradır. Aileye göre:

| Aile | Konu | Tipik örnekler | Bölüm |
|---|---|---|---|
| `E00xx` | **Sözlük ve ayrıştırma** | beklenmeyen belirteç, eksik `)`, noktalı virgül (`;`), geçersiz sayı değişmezi, yanlış girinti/yeni satır | 2, 3 |
| `E01xx` | **Sürüm, öznitelik, yapılandırma, ABI** | "bu sürümde desteklenmiyor" (`E0101`…`E0109`), bilinmeyen öznitelik, geçersiz `extern "..."` ABI adı | 14, 15, 16.5 |
| `E02xx` | **Tür denetimi** | tür uyuşmazlığı, bilinmeyen tür, yanlış argüman sayısı/adı, özel öğe erişimi, kısıt karşılanmadı, `Float` için `Eq` | 4, 6, 9, 10 |
| `E03xx` | **Sahiplik, ödünç, ömür** | taşınmış değer kullanıldı, ödünç çakışması, `let`'e atama, `inout` olmayan yere `&`, `E0310` kaçış | 5, 12 |
| `E04xx` | **Desen ve tahsis denetimi** | `E0401`–`E0419`: `match` eksikliği (exhaustive değil), desen türü uyuşmazlığı; `E042x`: `E0421` `@noalloc` tahsisi | 8, 9, 12.17 |
| `E05xx` | **Tensör biçimi [0.4]** | `E0501` biçim uyuşmazlığı, `E0502` bilinmeyen cihaz, `E0503` `grad` dışı işlem | 16.3 |
| `E09xx` | **Arayüz ve `impl` uyumu** | eksik metot, fazla metot, imza uyuşmazlığı, yinelenen `impl`, `impl` yanlış modülde, `@derive` çakışması | 9.7, 10 |
| `W0xxx` | **Uyarı** (derleyici) | kullanılmayan değişken, kullanılmayan `use`, `@must_use` sonucu, `@deprecated`, ulaşılamayan kod | 14 |
| `L0xxx` | **Lint** (`cantle lint`) | unsafe gerekçesi eksik, döngü şüphesi, kullanılmayan sonuç, `Drop`'suz FFI alanı | 12.12, 12.16, 15.7 |

**Not:** `E04xx` iki alt aralığa bölünmüştür: `E0401`–`E0419` desen eşleme, `E0420`–`E0429` kaynak/tahsis denetimi. `E0421` plan §6.6'da sabitlenmiş bir koddur (`@noalloc`).

### 17.3 Şekil ve ileri sürüm tanıları

`E05xx` ailesi **tensör ve biçim** denetimine ayrılmıştır; 0.4'te etkinleşir. 0.1'de bu aileye düşen bir kod yoktur; 0.1 derleyicisi tensör yapılarını `E0103` ile reddeder (16.5).

```text
hata[E0501]: tensör biçimleri `matmul` için uyumsuz
  --> src/model.cnt:12:15
   |
12 |     let z = x.matmul(x)
   |             ^^^^^^^^^^^ `[128, 784]` × `[128, 784]`: iç boyutlar `784` ve `128` eşit değil
   |
yardım: `x.transpose()` ile `[784, 128]` elde edin ya da `w` tensörünü (`[784, 10]`) çarpın
```

| Kod | Ad | Örnek | Sürüm |
|---|---|---|---|
| `E0501` | Tensör biçimi uyumsuz | `[128, 784]` × `[128, 784]` | 0.4 |
| `E0502` | Cihaz uyumsuz | CPU tensörü ile GPU tensörü aynı işlemde | 0.4 |
| `E0503` | Türevlenemez işlem (`with grad`) | `grad` fonksiyonunda `print` | 0.4 |
| `E0504` | Dinamik biçim (`?`) çalışma zamanı denetimi başarısız | `reshape` | 0.4 |

### 17.4 Örnek tanılar

**Kaçış (sahiplik) — `E0310`** (plan §6.4):

```text
hata[E0310]: `p` ödünç olarak döndürülemez; kapsamından daha uzun yaşıyor
  --> src/main.cnt:3:5
   |
 3 |     p
   |     ^ `p` bu kapsamın sonunda yok edilecek
   |
yardım: değeri kopyalayarak döndür (`p.clone()`) ya da `p`'yi kapsamın dışında tanımla
```

**Tahsis (`@noalloc`) — `E0421`** (plan §6.6):

```text
hata[E0421]: `@noalloc` fonksiyonu heap tahsisi yapamaz
  --> oyun/kare.cnt:8:13
   |
 8 |     let l = [1, 2, 3]
   |             ^^^^^^^^^ `List<Int>` tamponu heap'te ayırır
   |
yardım: `Array<Int, 3>` (sabit boyut, stack'te) kullan ya da `@noalloc`'u kaldır
```

**Ödünç çakışması — `E0320`** (12.9; taslak kod):

```text
hata[E0320]: `l` burada `inout` ödünç alınmışken yeniden kullanılıyor
  --> src/main.cnt:5:17
   |
 5 |     topla(&l, l.len())
   |            --  ^^^^^^ ikinci erişim: `inout` ödünç sürüyor
   |            |
   |            `inout` ödünç burada başladı ve çağrı boyunca sürer
   |
yardım: önce `let n = l.len()` hesaplayın, sonra `topla(&l, n)` çağırın
```

**Sürüm tanısı — `E0104`** (16.5):

```text
hata[E0104]: `region` bloğu bu sürümde (0.1) desteklenmiyor
  --> src/grafik.cnt:4:5
   |
 4 |     region g {
   |     ^^^^^^^^ bu yapı 0.2 sürümünde gelecek
   |
yardım: 0.1'de `Shared<T>` + `Weak<T>` (12.12) ya da `Box<T>` (12.13) kullanın
```

**Uyarı — `W0103`** (14.3):

```text
uyarı[W0103]: `@must_use` fonksiyonunun sonucu kullanılmadı
  --> src/main.cnt:6:5
   |
 6 |     kaydet("not.txt", "merhaba")
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^ bu `Result<(), FsError>` değeri yok sayılıyor
   |
yardım: `?` ile aktarın ya da bilinçli yok saymak için `let _ = kaydet(...)` yazın
```

### 17.5 Uyarılar (`W0xxx`)

Uyarılar derlemeyi durdurmaz; `--deny warnings` ile hata yapılabilir, `cantle lint` raporlar.

| Kod | Ad | Örnek | Bölüm |
|---|---|---|---|
| `W0101` | Kullanılmayan değişken | `let x = 1` ve hiç kullanılmaması | 5 |
| `W0102` | Kullanılmayan `use` | `use geo.Nokta` ama `Nokta` kullanılmıyor | 13.3 |
| `W0103` | `@must_use` sonucu kullanılmadı | `kaydet(...)` | 14.3, 11.9 |
| `W0104` | `@deprecated` öğe kullanımı | `eski_baglan(...)` | 14.3 |
| `W0105` | Ulaşılamayan kod | `return` sonrası deyim | 8.7 |
| `W0106` | Kullanılmayan `var` (hiç değiştirilmeyen `var`) | `var x = 1` sonra `x = 2` yok | 5 |

Kurallar:

- `let _ = ifade` açık yok saymadır ve `W0103`'ü susturur (8.3).
- `_` ile başlayan değişken adları (`_gecici`) `W0101` üretmez.
- **Gereksiz atama (`x = x`) uyarı üretmez** (T-27, 5.9); 0.1'de böyle bir lint yoktur.

### 17.6 Lint kuralları (`L0xxx`)

`cantle lint` derleyicinin ürettiği uyarılara ek olarak stil ve güvenlik kurallarını denetler (plan §11.2: "unsafe gerekçesi, kullanılmayan sonuç, döngü şüphesi..."). Lint kuralları **öneridir**: hata değildir, `--deny lint` ile hata yapılabilir.

| Kod | Ad | Ne arar | Öneri | Bölüm |
|---|---|---|---|---|
| `L0001` | `unsafe gerekçesi eksik` | `unsafe` bloğundan önceki yorumda gerekçe yok | Bloğun üstüne `// Gerekçe: ...` yazın | 12.16 |
| `L0002` | `döngü şüphesi` | Yapı alanlarında `Shared<T>` döngüsü (bir `Weak<T>` ile kırılmamış) | Döngüyü `Weak<T>` ile kırın (12.12) | 12.12 |
| `L0003` | `kullanılmayan sonuç` | `Result`/`Option` döndüren ama `@must_use` işaretsiz çağrı sonucu yok sayılıyor | `?`, `match` ya da `let _ =` | 11.9 |
| `L0004` | `Drop'suz FFI tutamacı` | `pub` yapıda ham işaretçi alanı var ama `Drop` yok | `Drop` uygulayın ya da alanı özel yapın (15.7) | 15.7 |
| `L0005` | `kullanılmayan etiket` | Etiketli döngüde hiç kullanılmayan etiket | Etiketi kaldırın | 8.6 |
| `L0006` | `sabit olmayan const` | `const` öğede tahsis yapan ifade | Sabit ifade kullanın | 5.8 |

Kurallar:

- Lint çıktısı `lint[L0001]: ...` biçimindedir; `--json` ile makine-okur.
- Lint kuralları **kapatılabilir** (`cantle lint --allow L0001`), ancak `unsafe gerekçesi` kuralı (L0001) plan gereği **önerilir** düzeyindedir; `unsafe` içeren her kütüphane CI'da bunu açık tutmalıdır.
- Lint listesi taslaktır; 0.1'den sonra yeni kurallar **eklenebilir**, mevcut kodun anlamı değişmez.

### 17.7 `--explain`, JSON çıktısı ve tanı testleri

- **`cantle --explain <kod>`:** kodun açıklamasını, örneğini ve yanlış/doğru kod karşılaştırmasını gösterir (plan §13.4). Açıklamalar bu belgenin 17. bölümüne ve `docs.cantle.dev` hata indeksine bağlanır.
- **`--json`:** her tanı `{ "kod": "E0310", "önem": "hata", "mesaj": "...", "dosya": "...", "satır": 3, "sütun": 5, "yardım": "...", "notlar": [...] }` biçiminde bir nesnedir (alan adları taslak).
- **Tanı testleri (golden tests):** her tanı kodu için en az bir `hata[KOD]: ...` beklenen çıktıyı birebir karşılaştıran test vardır; tanı metni değişirse test kırılır (plan §13.4).
- **Tanı sırası belirlenimlidir** (dosya, satır, sütun, kod); `--json` çıktısı da bu sırayla üretilir.
- **Editör deneyimi:** LSP aynı tanıları yayınlar; hata kurtarma sayesinde eksik kodda bile anlamlı öneriler sunulur.

---

<a id="bolum-18"></a>
## 18. Açık Sorular

### 18.1 Bu listenin kullanımı

Bu bölüm, planın (veya bu referans taslağının) **karara bağlamadığı** noktaları tek yerde toplar. Her satır bir **açık sorudur** (`S-xx`); gövde metninde bir yerde `S-xx` görürseniz, oradaki kural bir **taslak karardır**, kesin değildir.

| Alan | Anlamı |
|---|---|
| **ID** | Kararlı kimlik; metin içi bağlantılar bunu kullanır. |
| **Konu** | Tartışılan karar. |
| **Seçenekler** | Değerlendirilen seçenekler (kısa). |
| **Öneri** | Bu taslağın eğilimi; bağlayıcı değildir. |
| **Bölüm** | İlgili referans bölümü. |

Kural: Bir `S-xx` kapatıldığında, bu belgedeki ilgili **taslak karar (T-xx)** da güncellenir ve soru tablodan çıkarılıp 18.3'teki karar günlüğüne yazılır. 0.1 yayımından önce **bütün** `S-xx`'ler ya kapatılmalı ya da "0.1 sonrası" olarak işaretlenmelidir.

### 18.2 Açık sorular tablosu

| ID | Konu | Seçenekler | Öneri | Bölüm |
|---|---|---|---|---|
| S-01 | `loop` ve etiketli döngüler 0.1'de kalıcı mı? | (a) Kalsın (T-12); (b) `loop` kalksın, yalnızca `while`/`for`; (c) etiketli döngü kalsın, `loop` kalksın | (a) kalsın: `break` değer taşımadığı için `loop` yalnızca "sonsuz döngü" adıdır, zararsız | 8.6 |
| S-02 | `borrow self` alıcısı | (a) `self` ile eşdeğer (T-31); (b) kaldırılsın; (c) `self` = `borrow self`, ayrıca `inout self` | (a) 0.1'de eşdeğer kalsın; UI (0.5) ayrımı gerektirirse (c) | 6.5 |
| S-03 | Yapı oluşturma: `{ }` mü `( )` mü tek biçim? | (a) İkisi de (T-53); (b) yalnızca `{ }`; (c) yalnızca `( )` | (a) 0.1'de ikisi; 1.0'da `( )`'yi kaldırmayı değerlendir | 9.3 |
| S-04 | Tür düzeyi ilişkili öğelerde ayırıcı: `::` mi `.` mi? | (a) `::` (T-38); (b) `.` (plan örnekleri: `Shared.new`); (c) bağlama göre ikisi | (a) `::`; plan örnekleri 0.1 öncesi güncellenmeli | 6.11, 12.12 |
| S-05 | Dönüş türünde `let T` yazımı | (a) Kalsın (T-05); (b) `&T` benzeri ayrı sözdizimi; (c) ödünç döndürme yalnızca `self` metotlarında olsun | (a) kalsın: ödünç döndürmenin tek yolu | 5.7, 12.11 |
| S-06 | Dönüş türü çıkarımı | (a) Çıkarılmaz (T-24: yazılmazsa `()`); (b) bloklu `fn`'de gövdeden çıkar; (c) yalnızca özel fonksiyonlarda çıkar | (a) 0.1'de açık yazım; çıkarım sonraki sürümde değerlendirilebilir | 6.4, 4.17 |
| S-07 | Varsayılan parametre / geç başlatma | (a) Yok (0.1); (b) varsayılan parametre; (c) `let x: T` sonra tek atama | (a); alternatif olarak `if` ifadesi ve `Nokta::yeni` yeterli | 6.3, 5.3 |
| S-08 | `region.alloc` dönüş türü ve bölge tutamacı | (a) `Arena<T>` tutamacı, `Id<T>` ile erişim; (b) doğrudan `Id<T>` dönüş; (c) `&T` benzeri ödünç | (a) 0.2'de karar; 0.1'de kapalı | 12.14 |
| S-09 | `as` dönüşüm işleci | (a) Yok; açık `to_*` metotları (T-17, T-43); (b) `as` yalnızca sayılar arası; (c) `as` yalnızca işaretçiler arası | (a) yok; işaretçi dönüşümü `transmute` | 7.9, 4.3, 15.4 |
| S-10 | Tamsayı tasarımı: varsayılan `Int` (i64), kısa adlar (`u8`, `i64`), taşma davranışı, `isize`/`usize` | (a) T-07/T-14/T-61 (taşma panikler, kısa adlar takma ad); (b) platforma bağlı `isize`/`usize` ekle; (c) release'de taşma sarmalasın | (a); `S-36` bu soruya birleştirildi | 4.3 |
| S-11 | `pub(crate)`, `pub(super)` görünürlükleri | (a) Yok (0.1); (b) `pub(paket)` ekle; (c) `pub` + `internal` ayrı sözcük | (a); çok modüllü kütüphanelerde (b) değerlendirilebilir | 13.4 |
| S-12 | `use` gruplama ve yeniden adlandırma | (a) `as` var, gruplama yok (0.1); (b) `use a.{b, c}` ekle; (c) `use a.b as _` (içe aktarmadan uygulama) | (a); gruplama 0.2'de dilbilgisine eklenebilir | 13.3 |
| S-13 | Takma ad kapsamı ve `where` cümleleri | (a) Takma ad modül kapsamlı, `where` yok; (b) `where` cümlesi; (c) takma ad genel (her yerde) | (a); `where` ilişkili türlerle (0.3) birlikte | 4.16, 10.6 |
| S-14 | Demet yapıları (`struct Nokta(Float, Float)`) | (a) Yok (0.1); (b) ekle; (c) yalnızca tek alanlı sarmalayıcı (`struct Kimlik(Int)`) | (a); FFI sarmalayıcıları normal yapıyla yazılır | 9.1, 15.6 |
| S-15 | Desen türleri: `\|` veya, aralık, `@`, dilim, `&` | (a) 0.1'de `\|`, tamsayı/karakter aralığı, `@` var; dilim ve `&` yok; (b) hepsi 0.1'de; (c) hiçbiri | (a); `&` deseni (T-58) 0.2'de | 9.6 |
| S-16 | `for` yinelemesinde bağlama modu (`for (p, v) in ...`, `query(inout Position, let Velocity)`) | (a) `for x in liste` ödünç, `iter_mut()` değiştirilebilir (T-47); (b) `for inout x in liste` sözdizimi; (c) ECS'ye özel `query(inout ...)` sözdizimi | (a) 0.1; (c) 0.6'da ECS için ayrıca değerlendirilecek | 12.10, 16.4 |
| S-17 | Adlandırılmış argümanların sırası | (a) Parametre sırasında (T-35); (b) serbest sıra; (c) yalnızca son parametreler adlandırılabilir | (a) | 6.3 |
| S-18 | Kapanış yakalama: ödünç mü taşıma mı? `move` gerekir mi? | (a) Varsayılan ödünç (T-36), `move` yok; (b) `move` anahtar sözcüğü; (c) yakalama açık liste (`\|x\| [a] ...`) | (a); `move` 0.3'te async ile birlikte değerlendirilebilir | 6.7 |
| S-19 | Operatör aşırı yükleme | (a) Yok (0.1); (b) `Add`, `Sub`, ... arayüzleri; (c) yalnızca `==`/`<` (Eq/Ord) | (a); sayısal türler dışında adlı metotlar | 7.10 |
| S-20 | Satır içi modüller (`mod ad { ... }`) | (a) Var, dosya modülüyle aynı kurallar (Taslak); (b) Yok, yalnızca dosya; (c) Yalnızca `test` için | (a) 0.1 dilbilgisi destekler; yol/görünürlük aynı | 13.2 |
| S-21 | `const fn` ve ilişkili sabitler | (a) Yok (0.1, T-54); (b) `const fn`; (c) ilişkili sabit (`impl` içinde `const`) | (a); 0.2'de (b) değerlendirilebilir | 5.8, 9.5 |
| S-22 | `main` `Result` döndürebilir mi? | (a) Hayır (0.1); (b) `fn main() -> Result<(), E>`; (c) `fn main() -> !` | (a) 0.1; (b) 0.2'de | 6.13, 11.3 |
| S-23 | Global durum / `static` | (a) Yok (0.1); (b) `const` yeterli; (c) `static` + `Mutex` (0.3) | (a); global değiştirilebilir durum 0.3'te `static Mutex<T>` ile gelebilir | 5.8 |
| S-24 | `any` sınırları [0.2] | (a) Yalnızca `any Arayüz`; (b) `any` (herhangi bir tür); (c) `any A + B` (çok arayüzlü) | (a) 0.2; (c) 0.3'te değerlendirilebilir | 4.14 |
| S-25 | `Weak<T>` `Send`/`Sync` mi? [0.3] | (a) `Weak<T>`, `Shared<T>` gibi (`T: Send + Sync`); (b) `Weak` her zaman `Send`; (c) `Weak` hiç `Send` değil | (a) | 12.12, 12.18 |
| S-26 | Yıkım sırası ayrıntıları (geçiciler, alanlar, kapanışlar) | (a) Ters tanım sırası, geçiciler ters oluşturma sırası (Taslak); (b) tanım sırası; (c) tanımlanmamış (uygulamaya bırakılmış) | (a) | 12.15 |
| S-27 | Panik davranışı: unwind mi abort mu? | (a) Varsayılan abort; `--unwind` 0.3; (b) varsayılan unwind; (c) her zaman abort | (a) 0.1: panik süreci durdurur (T-29 ile tutarlı) | 11.8 |
| S-28 | `extern` ayrıntıları: fonksiyon işaretçileri, `@repr(c)` enum, ABI adları, yapı döndürme | (a) `extern "c"` + `extern "c" fn(...)` + 16 bayta kadar yapı döndürme (Taslak); (b) daha geniş ABI desteği; (c) yalnızca işaretçi ve tamsayılar | (a) 0.1 | 15.2, 15.3, 15.4 |
| S-29 | `?` dönüşümü `From` üzerinden mi? | (a) Evet, `From` (plan §15.2); (b) aynı tür zorunlu; (c) `From` + açık `map_err` yeterli | (a) | 11.3 |
| S-30 | Dizi tekrar değişmezi `[x; N]` | (a) 0.1'de var (dilbilgisi); (b) yalnızca sabit ifadeler; (c) yok | (a) yalnızca `N` sabit ve `x` kopyalanabilir/`Clone` ise | 4.9 |
| S-31 | Metin türleri ayrıntıları: `String`/`StringBuilder`/`StringView`, `print` prelude'da mı? | (a) `print` prelude'da değil, `use std.io.print` gerekir (Taslak); (b) prelude'da; (c) `println` da prelude'da | (a); prelude'u küçük tutmak | 4.6, 13.3 |
| S-32 | `match` kollarında virgül | (a) Bloklu kollarda isteğe bağlı (T-49); (b) her zaman zorunlu; (c) hiç zorunlu değil | (a) | 9.6 |
| S-33 | `Id<T>` geçersizleşmesi [0.2] | (a) Jenerasyon artışı, eski `Id` `None` (Taslak); (b) derleme zamanı bölge ömrü; (c) `Option` yerine panik | (a) | 12.14 |
| S-34 | Türlerde `@must_use` | (a) 0.1'de yok, yalnızca fonksiyonlarda; (b) türlerde de var (`Result`/`Option` otomatik); (c) yalnızca `Result`/`Option` | (b) 0.2'de değerlendirilebilir; 0.1'de (a) | 14.3, 11.9 |
| S-35 | `test`/`bench` için ayrı giriş noktası | (a) Gerekmez, `cantle test` kendi girişini üretir (Taslak); (b) `test main` gerekir; (c) yalnızca `main` içinden `run_tests()` | (a) | 14.6, 13.7 |
| S-36 | — | S-10'a birleştirildi | — | 4.3 |
| S-37 | `inout` parametrenin kapsamı ve kaçamaması; ödünç saklayan kullanıcı türleri | (a) Ödünç saklanamaz; `StringView` dışında ödünç alan yok (Taslak); (b) `let` alanlı türler; (c) `inout` projeksiyonu (0.3) | (a) 0.1; (c) 0.3 | 12.5, 12.11 |
| S-38 | İndeksleme kopya mı ödünç mü? `push` taşır mı? | (a) `l[i]` kopyalar (Tür `Clone` ise), `push(sink)` taşır (Taslak); (b) `l[i]` ödünç döndürür; (c) ikisi de ödünç | (a) 0.1 | 4.9 |
| S-39 | Arayüz varsayılan metotlarının görünürlüğü | (a) Arayüz metotları `pub` (Taslak); (b) `pub` yazılabilir; (c) varsayılan metotlar `pub` değil | (a) | 10.5 |
| S-40 | `assert` ile `expect` ayrımı; `assert_eq` benzeri yardımcılar | (a) `assert` her kipte denetler, `expect` yalnızca testte (Taslak); (b) `assert` üretimde kaldırılır; (c) `assert_eq` ekle | (a) 0.1 | 14.6, 11.7 |
| S-41 | Biçim belirteci ayrıntıları (`{:?}`, iç içe genişlik, adlandırılmış argüman) | (a) 0.1: `[[dolgu]hizalama][isaret][#][0][genislik][.hassasiyet][tur]` (T-44), `{:?}` yok, iç içe genişlik yok; (b) `{:?}` (Show) ekle; (c) iç içe genişlik ekle | (a) | 4.6 |
| S-42 | Standart arayüz metot adları ve imzaları (`eq`, `cmp`, `hash`, `show`, `format`, `clone`, `default`, `from`, `message`, `drop`) | (a) Bu belgedeki adlar (Taslak); (b) plan §7.2/§15.2'deki adlar; (c) `compare`/`to_string` gibi alternatifler | (a) | 10.7 |

### 18.3 Karar günlüğü (bu taslakta verilen taslak kararlar)

Açık sorulardan bağımsız olarak, bu taslakta **verilmiş** ve planla çelişmeyen kararlar `T-xx` kimlikleriyle işaretlenmiştir. Tam liste:

| Aralık | Konu |
|---|---|
| T-01…T-12 | Sözlük ve sözdizimi: rezerve sözcükler (T-01), BOM (T-02), belge yorumları (T-03), NFC (T-04), `let T` dönüşü (T-05), tamsayı soneki (T-06), varsayılan `Int` (T-07), `f32`/`f64` soneki (T-08), `{`/`}` kaçışları (T-09), yeni satır kuralı (T-10), belirsizlik (T-11), `loop`/etiket (T-12) |
| T-13…T-24 | Türler: beklenen türden dizi değişmezi (T-13), kısa tamsayı adları (T-14), `Float` `Eq`/`Ord` uygulamaz (T-15), kayan noktada `%` (T-16), `try_to_*` (T-17), `Char` 4 bayt (T-18), `String` indekslenmez (T-19), demet 2–12 (T-20), `Shared::clone` atomik (T-22), `Self` (T-23), dönüş türü çıkarılmaz (T-24) |
| T-25…T-37 | Öğeler ve fonksiyonlar: ilişkili tür yok (T-25), bağlamada ilk değer (T-26), gereksiz atama uyarısı yok (T-27), gölgelenen değerin yıkımı (T-28), `drop`'ta panik (T-29), yerel `const` yok (T-30), `borrow self` ≡ `self` (T-31), iç içe `fn` yok (T-32), kapanışta `return` (T-33), adlandırılmış argüman sırası (T-34, T-35), kapanış ödünç yakalar (T-36), `impl` tanımlayan modülde (T-37) |
| T-38…T-50 | İşleçler ve denetim: `::`/`.` ayrımı (T-38), `main` argümanları (T-39), soldan sağa değerlendirme (T-40), `String` `+` yok (T-41), bit işleçleri karşılaştırmadan sıkı (T-42), `to_*` doygun (T-43), biçim belirteci (T-44), kuyruk çağrısı garantisi yok (T-46), `inout` yineleyici (T-47), `match` bağlama sahipliği (T-48), bloklu kolda virgül isteğe bağlı (T-49), `todo`/`unreachable` (T-50) |
| T-51…T-61 | Yapılar ve arayüzler: alan virgülü (T-51), alan varsayılanı (T-52), iki yapı değişmezi biçimi (T-53), ilişkili sabit yok (T-54), varyant alanları (T-55), yapı deseninde tüm alanlar (T-56), türetilen `impl` belgede (T-57), `&` deseni 0.2 (T-58), boş `impl` (T-59), turbofish (T-60), taşma panikler (T-61) |

**Not:** `T-21` T-13 ile aynıdır; `T-45` (Debug `{:?}`) kullanımdan kaldırılmıştır (0.1'de `{:?}` yoktur, S-41).

---

<a id="bolum-19"></a>
## 19. Terimler Sözlüğü (Türkçe–İngilizce)

### 19.1 Terimler

Bu sözlük, bu belgede geçen Türkçe terimlerin İngilizce karşılıklarını ve kısa tanımlarını verir. Kaynak kodda kullanılan anahtar sözcükler **İngilizce** kalır (`fn`, `let`, `struct`, `match`...); bu sözlük yalnızca **belge dilindeki** terimler içindir. Bir terimin ilk geçtiği bölüm "Bölüm" sütunundadır.

| Türkçe terim | İngilizce | Kısa tanım | Bölüm |
|---|---|---|---|
| Öznitelik | Attribute | `@ad` biçiminde, öğeye bağlanan derleme zamanı meta verisi | 14.1 |
| Bağlama | Binding | `let x = ...` ile bir ada değer bağlama | 5.1 |
| Ödünç | Borrow | Sahiplik devretmeden geçici erişim (`let T`, `inout T`) | 12.5 |
| Ödünç çakışması | Aliasing conflict | Aynı değere aynı anda `inout` ve başka erişim | 12.9 |
| Ödünç denetleyici | Borrow checker | Ödünç kurallarını derleme zamanında uygulayan derleyici bileşeni | 12.9 |
| Bölge | Region / Arena | Toplu serbest bırakılan öbek bölgesi (`region g { ... }`, 0.2) | 12.14 |
| Kopyala-üzerine-yaz | Copy-on-write (CoW) | Değer kopyasının ilk yazmada gerçekleşmesi | 12.6 |
| Çöp toplayıcı | Garbage collector (GC) | Cantle'de **yoktur**; bellek `drop` ile deterministik yönetilir | 12.1 |
| Yıkım | Destruction / Drop | Değerin kapsam sonunda yok edilmesi; `Drop::drop` | 12.15 |
| Yıkım sırası | Drop order | Yerellerin ters tanım sırasıyla yıkılması | 12.15 |
| Yığın | Stack | Derleme zamanı boyutlu, kapsamla otomatik yönetilen bellek | 12.2 |
| Öbek | Heap | Çalışma zamanı tahsisli bellek (`Box`, `List`, `String` tamponları) | 12.2 |
| Öbek tahsisi | Heap allocation | `Box::new`, `List::push` gibi açık işlemler | 12.2 |
| Geçici değer | Temporary value | Bağlanmamış ifade sonucu; ifade sonunda yıkılır | 12.8 |
| Sahiplik | Ownership | Her sahipli değerin tek sahibi olması kuralı | 12.3 |
| Taşıma | Move | Sahipliğin devredilmesi; kaynak artık kullanılamaz | 12.4 |
| Kısmi taşıma | Partial move | Yapının yalnızca bir alanının taşınması | 12.4 |
| Kapsam | Scope | Bir adın görünür olduğu blok bölgesi | 5.5 |
| Gölgeleme | Shadowing | Aynı adla yeni bağlama; eski değer yıkılır | 5.4 |
| Yaşam süresi | Lifetime | Ödüncün geçerli olduğu bölge (yazılmaz, çıkarılır) | 12.11 |
| Ömür çıkarımı | Lifetime inference | Derleyicinin ödünç bölgelerini kendiliğinden belirlemesi | 12.11 |
| Kaçış | Escape | Yerel bir ödünç/değerin kapsamından daha uzun yaşaması (`E0310`) | 12.11 |
| Değer semantiği | Value semantics | Atama/geçmenin mantıksal kopya olması | 12.6 |
| Paylaşımlı sahiplik | Shared ownership | `Shared<T>` ile birden çok sahip, değişmez erişim | 12.12 |
| Zayıf tutamaç | Weak handle | `Weak<T>`; sahiplik vermez, `upgrade()` ile sahip olur | 12.12 |
| Döngüsel başvuru | Reference cycle | `Shared` döngüsü; `Weak` ile kırılır | 12.12 |
| Jenerasyonlu tutamaç | Generational handle | `Id<T>`; silinmiş öğeye erişim `None` döner | 12.14 |
| Ham işaretçi | Raw pointer | `*T` / `*mut T`; yalnızca `unsafe` içinde | 12.16 |
| Güvensiz blok | `unsafe` block | Ham işlemleri içeren, gerekçe yorumu zorunlu blok | 12.16 |
| Tanımsız davranış | Undefined behaviour (UB) | Güvenli kümede olmayan davranış | 12.16 |
| Tahsissizlik | Allocation freedom | `@noalloc`; fonksiyon ve çağırdıkları öbek tahsisi yapamaz | 12.17 |
| Sıcak yol | Hot path | Kare bütçesinde en sık çalışan kod; `@noalloc` hedefi | 12.17 |
| İş parçacığı | Thread | Yürütme iş parçacığı (0.3) | 12.18 |
| Veri yarışı | Data race | Aynı belleğe eşzamanlı çelişkili erişim; dil düzeyinde engellenir | 12.18 |
| Görev | Task | `async fn` çağrısının başlattığı hafif yürütme birimi (0.3) | 16.2 |
| Aktör | Actor | Durumu içinde tutan, yalnızca mesajla erişilen eşzamanlı birim | 16.2 |
| Kanal | Channel | Görevler arası tipli mesaj kuyruğu | 16.2 |
| Yapılandırılmış eşzamanlılık | Structured concurrency | Görevlerin kapsamdan kaçamaması; `Task.all`/`race`/`any` | 16.2 |
| Efekt | Effect | İmzada görünen yetenek (`with io`, `with grad`, `async`) | 16.2 |
| Tensör | Tensor | Biçimi türde taşınan çok boyutlu dizi | 16.3 |
| Biçim | Shape | Tensör boyutları `[M, N]` | 16.3 |
| Veri türü | Dtype | Tensör öğe türü (`Float32`, `Int32`...) | 16.3 |
| Görünüm | View | Kopyasız dilim; `TensorView`, `StringView` | 16.3, 4.6 |
| Otomatik türev | Automatic differentiation | `grad(f)` ile geri yayılım | 16.3 |
| Çekirdek | Kernel | GPU'da koşan `@gpu` fonksiyon | 16.3 |
| Döşeme | Tiling | Bellek erişimini iyileştiren döngü bloğu (`@tile`, 0.5) | 16.4 |
| Köprü | Bridge | Yabancı kütüphane/dil bağlantısı (Cantle Bridge) | 16.6 |
| Yabancı kaynak | Foreign source | `source = "pypi" \| "npm" \| "c" ...` | 13.5 |
| Paket | Package | `Cantle.toml` ile tanımlı en küçük derleme birimi | 13.5 |
| Kayıt defteri | Registry | `pkg.cantle.dev` paket dizini | 13.5 |
| Kilit dosyası | Lock file | `Cantle.lock`; tam sürümler, sha256 özetleri | 13.5 |
| Edition | Edition | Dil sürüm kipi (`2026`) | 13.9 |
| Modül | Module | Bir `.cnt` dosyası; `mod` ile bildirilir | 13.2 |
| Görünürlük | Visibility | Varsayılan özel; `pub` ile dışa açık | 13.4 |
| Yeniden dışa aktarma | Re-export | `pub use` | 13.3 |
| Ön bilgi | Prelude | Her dosyada otomatik görünen çekirdek türler | 13.3 |
| Tanı | Diagnostic | Derleyici mesajı: ne, neden, ne yapabilirsin | 17.1 |
| Tanı kodu | Diagnostic code | `E0xxx` / `W0xxx` / `L0xxx` | 17.2 |
| Hata kodu ailesi | Error family | Kodun alt sistem grubu (`E03xx` sahiplik gibi) | 17.2 |
| Lint | Lint | `cantle lint`'in öneri düzeyi kuralları (`L0xxx`) | 17.6 |
| Altın tanı testi | Golden test | Tanı çıktısını birebir karşılaştıran test | 17.7 |
| Açık soru | Open question | Karara bağlanmamış nokta (`S-xx`) | 18.2 |
| Taslak karar | Draft decision | Bu taslakta verilmiş, planla çelişmeyen karar (`T-xx`) | 18.3 |
| Normatif | Normative | "zorunludur" gibi bağlayıcı kural | 1.3 |
| Biçimlendirici | Formatter | `cantle fmt`; tek doğru biçim | 14.4 |
| Dil sunucusu | Language server | `cantle lsp` (LSP) | 13.8 |
| Doküman testi | Doc test | `///` yorumundaki `cnt` bloğunun koşturulması | 14.7 |
| Özellik testi | Property test | Rastgele girdilerle özellik sınama (0.4) | 14.6 |
| Kapsam raporu | Coverage | `cantle test --coverage` | 14.6 |
| Şablon | Template | `cantle new` ile üretilen proje iskeleti | 13.8 |
| Uyumluluk testi | Conformance test | 0.1 çıkış kriteri: 150+ test | 16.7 |
| Miri | Cantle Miri | `unsafe` kodun UB'sini yakalayan yorumlayıcı (0.3) | 12.16 |
| Sanitizer | Sanitizer | `cantle test --sanitizer=...` (0.2) | 15.9 |
| Arketip | Archetype | ECS'de bileşen bileşimiyle gruplanmış depolama | 16.4 |
| Sinyal | Signal | UI'da ince taneli tepkisel değer (`Signal<Int>`, 0.5) | 16.4 |
| Bildirimsel arayüz | Declarative UI | `Column { ... }` gibi çağrı tabanlı ağaç kurma | 16.4 |
| Sözleşme | Contract | `requires`/`ensures`/`invariant` (0.5) | 16.4 |
| Sürüm işareti | Version marker | `[0.2]`, `[0.3]` gibi belge işaretleri | 1.4 |

### 19.2 Terimlerin yazımı

- **Anahtar sözcükler İngilizcedir** (`fn`, `let`, `var`, `struct`, `enum`, `interface`, `impl`, `match`, `if`, `while`, `for`, `return`, `break`, `continue`, `use`, `mod`, `pub`, `unsafe`, `extern`, `test`, `bench`, `expect`, `true`, `false`, `self`, `Self`, `const`, `type`) ve çevrilmez.
- **Standart tür ve arayüz adları İngilizcedir** (`Int`, `String`, `List`, `Option`, `Result`, `Show`, `Eq`...).
- **Kullanıcı tanımlı adlar** Türkçe olabilir; tanımlayıcı kuralları (2.3) Unicode harfleri kabul eder: `Nokta`, `uzaklik`, `Sekil`.
- **Tür adları `CamelCase`, değer adları `lower_snake_case`, sabitler `SCREAMING_SNAKE_CASE`** olmalıdır (2.3; biçimlendirici ve lint önerir).

---

<a id="ek-a"></a>
## Ek A — Uçtan Uca Küçük Örnek

Bu ek, 0.1 taslağının bütün ana kurallarını tek bir dosyada gösterir: modül belgesi, `use`, türetme, yapı ve enum, `impl`, `Error` arayüzü, `Result`/`Err`, `match`, `for`, enterpolasyon, `if let`, `test` ve `bench`. Kod bir **tasarım taslağıdır**: 0.1 derleyicisi yayımlandığında bu dosya `cantle run`, `cantle test` ve `cantle bench` ile aynen çalışacak biçimde yazılmıştır.

```cnt
//! Cantle 0.1 — uçtan uca küçük örnek (Ek A).
//!
//! Çizim listesindeki şekillerin toplam alanını hesaplar ve geçersiz
//! yarıçapları raporlar. Tek dosyadır: `cantle run ornek.cnt`.

use std.io.print

/// Düzlemde bir nokta. Alanları `Float` olduğu için `Eq`/`Ord` türetilemez (T-15).
@derive(Clone, Show)
pub struct Nokta {
    pub x: Float,
    pub y: Float,
}

impl Nokta {
    /// Orijin noktası.
    pub fn sifir() -> Self {
        Nokta { x: 0.0, y: 0.0 }
    }

    /// İki nokta arasındaki kare uzaklık (karekök almadan).
    pub fn uzaklik_kare(self, diger: Nokta) -> Float {
        let dx = self.x - diger.x
        let dy = self.y - diger.y
        dx * dx + dy * dy
    }
}

/// Çizilebilir şekil: konumsal ve adlandırılmış varyant birlikte.
@derive(Clone, Show)
pub enum Sekil {
    Nokta(Nokta),
    Cember { merkez: Nokta, yaricap: Float },
}

/// Şekil işlemlerinin hata türü. `Error` arayüzü `Show` gerektirdiği için `Show` türetilir.
@derive(Clone, Show)
pub enum Hata {
    GecersizYaricap(Float),
}

impl Error for Hata {
    fn message(self) -> String {
        match self {
            Hata::GecersizYaricap(r) => "geçersiz yarıçap: {r}",
        }
    }
}

/// Pi sayısı; sabit bağlamda kullanılabilir.
const PI: Float = 3.14159265358979

/// Şeklin alanı. Noktanın alanı sıfırdır; negatif yarıçap `Err` döndürür.
/// `let` parametre: çağıran şekli ödünç verir, kopya gerekmez (6.5).
pub fn alan(sekil: let Sekil) -> Result<Float, Hata> {
    match sekil {
        Sekil::Nokta(_) => Ok(0.0),
        Sekil::Cember { yaricap, .. } => {
            if yaricap < 0.0 {
                return Err(Hata::GecersizYaricap(yaricap))
            }
            Ok(PI * yaricap * yaricap)
        }
    }
}

fn main() {
    let sekiller: List<Sekil> = [
        Sekil::Nokta(Nokta::sifir()),
        Sekil::Cember { merkez: Nokta { x: 1.0, y: 2.0 }, yaricap: 2.0 },
        Sekil::Cember { merkez: Nokta::sifir(), yaricap: -1.0 },
    ]
    let adet = sekiller.len()
    var toplam = 0.0
    var hata_sayisi = 0
    for s in sekiller {
        match alan(s) {
            Ok(a) => { toplam += a },
            Err(h) => {
                hata_sayisi += 1
                std.io.eprintln("hata: {h.message()}")
            },
        }
    }
    print("şekil: {adet}, toplam alan: {toplam:.2}, hata: {hata_sayisi}")

    let orijin = Nokta::sifir()
    print("orijinden (3, 4)'e kare uzaklık: {orijin.uzaklik_kare(Nokta { x: 3.0, y: 4.0 })}")

    if let Ok(birim) = alan(Sekil::Cember { merkez: Nokta::sifir(), yaricap: 1.0 }) {
        print("birim çemberin alanı ≈ {birim:.3}")
    }
    if hata_sayisi > 0 {
        print("bazı şekiller geçersizdi, atlandı")
    }
}

test "alan hesapları" {
    match alan(Sekil::Cember { merkez: Nokta::sifir(), yaricap: 2.0 }) {
        Ok(a) => { expect a > 12.5 },
        Err(_) => { expect false },
    }
    match alan(Sekil::Nokta(Nokta::sifir())) {
        Ok(a) => { expect a == 0.0 },
        Err(_) => { expect false },
    }
    match alan(Sekil::Cember { merkez: Nokta::sifir(), yaricap: -1.0 }) {
        Ok(_) => { expect false },
        Err(h) => { expect h.message().contains("yarıçap") },
    }
}

bench "toplam alan" {
    let sekiller: List<Sekil> = [
        Sekil::Cember { merkez: Nokta::sifir(), yaricap: 1.0 },
        Sekil::Cember { merkez: Nokta::sifir(), yaricap: 2.0 },
        Sekil::Nokta(Nokta::sifir()),
    ]
    var toplam = 0.0
    for s in sekiller {
        match alan(s) {
            Ok(a) => { toplam += a },
            Err(_) => { },
        }
    }
    toplam
}
```

**Hangi kural nerede gösteriliyor?**

| Örnekteki kullanım | İlgili bölüm |
|---|---|
| `//!` modül belgesi ve `///` doküman yorumları | 14.7 |
| `use std.io.print`; `print`'in ön bilgide olmaması (S-31) | 13.3, 4.6 |
| `@derive(Clone, Show)`; `Float` alanlı yapıda `Eq` türetilememesi (T-15) | 9.7, 14.2 |
| `impl Nokta`, `Self`, ilişkili fonksiyon `Nokta::sifir()` (T-38 `::`) | 9.4, 10.2 |
| Konumsal (`Nokta(Nokta)`) ve adlandırılmış (`Cember { ... }`) varyantlar | 9.3 |
| `Error` arayüzünün `Show` gerektirmesi; `message(self)` uygulaması | 10.7, 11.4 |
| `const PI: Float = ...` | 5.6 |
| `match` + `..` kalan deseni; blok gövdeli kollar (T-49) | 7.4, 7.6 |
| `return Err(...)`; `main` içinde `?` kullanılmaması (S-22) | 11.3 |
| `for s in sekiller` listeyi ödünçle yineler (S-16); `s` ödünçtür, `alan(let Sekil)` kopya istemez | 12.10 |
| `{toplam:.2}` biçim belirteci (T-44) | 4.6 |
| `if let Ok(birim) = ...` | 7.5 |
| `test "..." { ... expect ... }` | 14.6 |
| `bench "..." { ... }` ve gövdenin son ifadesinin ölçülmesi | 14.6 |
| Noktalı virgül yok; blok ve satır sonu tabanlı sözdizimi | 5.2 |

Bu dosyanın derlenmesi için gereken koşullar: 0.1 sürümü; `std.io` ve `std.core` katmanları; `List<T>` için `len()`, `String` için `message()`/`contains()`. Örnekte 0.2+ özellikleri (`region`, `Shared`, `async`, `grad`) bilinçli olarak kullanılmaz; bu özellikler §16'da ayrı örneklerle gösterilir.

---

<a id="ek-b"></a>
## Ek B — Plan Kararlarıyla Tutarlılık Kontrol Listesi

Bu ek, proje planındaki (`Cantle-Proje-Plani.md`) her ana kararın bu referansta nerede karşılandığını gösterir. "Durum" sütunu: **Uyumlu** = planla birebir aynı; **T-xx** = planın sessiz kaldığı yerde bu belgenin verdiği taslak karar (18.3); **S-xx** = planın karara bağlamadığı, bu belgenin açık soru olarak bıraktığı nokta (18.2); **Kapsam dışı** = dil referansının konusu değil (lisans, yönetişim, benimsenme).

### B.1 Karar eşlemesi

| Plan kararı (plan §) | Bu referansta | Durum |
|---|---|---|
| Tasarım ilkeleri: GC yok, `null` yok, istisna yok, makro yok, sıfır maliyet (§4) | 1.2, 11.1, 12.1 | Uyumlu |
| "60 saniyede Cantle" turu (§5.1) | 3 (tam dilbilgisi), Ek A | Uyumlu |
| Sözdizimi: blok tabanlı, noktalı virgül yok, ifade yönelimli `if`/`match` (§5.2) | 5.2, 7.1, 7.6, 7.7 | Uyumlu |
| Parametre modları: `let` (varsayılan), `inout`, `sink`; kopya yok, sürpriz yok (§5.3) | 6.2–6.5, 12.5, 12.7 | Uyumlu |
| Yapılar, enumlar, desen eşleme (§5.4) | 9.2–9.3, 7.4–7.6 | Uyumlu; demet yapıları yok (S-14) |
| Arayüzler ve tekilleştirilen generikler (§5.5) | 10.1–10.7 | Uyumlu; metot adları S-42 |
| Hata yönetimi: `Option`/`Result`, `?`, panik, istisna yok (§5.6) | 11.1–11.9 | Uyumlu; `Result` `@must_use` değil (S-34) |
| Modüller, paketler, testler: `use`, `pub`, `test`, `bench`, `expect` (§5.7) | 13.1–13.4, 14.6 | Uyumlu |
| `unsafe` blokları, düşük seviye (§5.8) | 12.16, 15.1–15.9 | Uyumlu |
| GC yok; deterministik bellek (§6.1) | 12.1, 12.2, 12.15 | Uyumlu |
| Yapı taşları: değer, `Box`, `Shared`/`Weak`, `region` (§6.2) | 12.2, 12.12–12.14 | Uyumlu |
| Değer semantiği ve kopyala-üzerine-yaz (§6.3) | 12.3, 12.6, 12.4 | Uyumlu |
| Ömürler yazılmadan güvenlik, ömür çıkarımı (§6.4) | 12.11 | Uyumlu |
| Döngüsel ve paylaşımlı grafikler: `Shared`/`Weak`/`new_cyclic`, `region`+`Arena`+`Id` (0.2), `Box` ile özyinelemeli tür (§6.5) | 12.12, 12.13, 12.14 | Uyumlu |
| `@noalloc`: sıcak yol garantisi (§6.6) | 12.17, 14.3 | Uyumlu |
| `unsafe`: Miri (0.3), satır sayısı hedefi <%5 (§6.7) | 12.16, 15.9 | Uyumlu |
| Modelin sınırları (§6.8) | 12.19 | Uyumlu |
| Türler: tamsayılar, `Float`, `String`/`StringView`/`StringBuilder`, koleksiyonlar (§7.1) | 4.1–4.9 | Uyumlu; sayı taşması T-61 |
| Çıkarım, generikler, kısıtlar (§7.2) | 5.7, 10.2–10.4 | Uyumlu |
| Efektler: `with io`, `grad`, `async` (§7.3) | 16.2 | Uyumlu; `io` 0.5, `grad` 0.4 |
| `unsafe` ve tanımsız davranış (§7.4) | 12.16, 15.9 | Uyumlu |
| Eşzamanlılık: mesajlaşma, yapılandırılmış görevler, `Send`/`Sync`, iptal (§8.1–8.4) | 16.2, 12.18 | Uyumlu (0.3) |
| AI: tensörler, biçim türleri, `grad`, `@gpu`, `par for` (§9.1–9.7) | 16.3 | Uyumlu (0.4); hata aileleri E05xx |
| Oyun: ECS, kare döngüsü, sıcak yeniden yükleme, `region` (§10.1–10.5) | 16.4, 12.14 | Uyumlu (0.6) |
| Web, uygulama, terminal CLI: tek ikili, CLI komutları (§11.1–11.4) | 13.8, 16.6, 16.7 | Uyumlu |
| Cantle UI: bildirimsel ağaç, GC'siz düğümler, `Signal` (§12.1–12.7) | 16.4 | Uyumlu (0.5) |
| Derleyici: Rust ile yazılım, ardışık düzen, artımlılık, belirlenimlilik (§13.1–13.3) | 17.1, 17.7 | Uyumlu |
| Tanı kodları ve hata mesajları (§13.4) | 17.1–17.7 | Uyumlu; kodlar taslak (17.2) |
| Arka uçlar: LLVM, Cranelift, SPIR-V; kendi arka ucu yok (§13.5) | 1.5, 16.7 | Uyumlu |
| Paket yöneticisi, kayıt defteri, `Cantle.toml`, `Cantle.lock` (§14.1) | 13.5 | Uyumlu |
| Biçimlendirici, LSP, hata ayıklayıcı, playground, `cantleup` (§14.2–14.6) | 13.8, 14.4 | Uyumlu |
| Standart kütüphane katmanları: `core`/`alloc`/`std`/`test` (§15.1–15.2) | 13.6 | Uyumlu |
| Kapsam dışı std alanları (§15.3) | 13.6 | Uyumlu |
| Cantle Bridge: C (0.1), C++ (0.2), Python (0.4), JS (0.2/0.5), WASM (0.4) (§16.1–16.10) | 15.1–15.9, 16.6 | Uyumlu |
| Güvenlik: dil düzeyi ve araç zinciri (§17.1–17.4) | 15.9, 17.6 | Uyumlu |
| Test piramidi, benchmark metodolojisi (§18.1–18.2) | 14.6, 17.7 | Uyumlu |
| Yol haritası: 0.1–1.0 fazları, MVP kapsamı (§19.1–19.4) | 16.1, 16.7 | Uyumlu |
| Depo yapısı (§20) | 13.1 | Uyumlu |
| Lisans, yönetişim, sürüm politikası (§21) | — | Kapsam dışı |
| Benimsenme stratejisi (§22) | — | Kapsam dışı |
| Açık sorular listesi (§25) | 18.2 | Uyumlu (S-01…S-42) |

### B.2 Bilinçli sapmalar

Planın örneklerindeki birkaç yazım, planın kendi metniyle çeliştiği ya da 0.1 taslağında netleşmediği için bu belgede farklı yazılmıştır. Sapmaların her biri bir kayda (`T-xx`/`S-xx`) bağlıdır ve plan güncellendiğinde bu satırlar kapanır.

| Plandaki yazım | Bu belgedeki yazım | Gerekçe / kayıt |
|---|---|---|
| `Shared.new(...)`, `World.new()`, `App.new(...)` | `Shared::new(...)`, `World::new()`, `App::new(...)` | Tür düzeyi ilişkili öğelerde `::`; plan örnekleri 0.1 öncesi güncellenmeli (T-38, S-04) |
| `Nokta(x: 1.0, y: 2.0)` | `Nokta { x: 1.0, y: 2.0 }` (parantez biçimi de geçerli) | Tek biçim `{ }`; `( )` 1.0'a kadar değerlendirilecek (T-53, S-03) |
| `SqliteHata(kod)` çağrısı (demet yapısı varsayımı) | `pub struct SqliteHata { kod: c_int }` | Demet yapıları 0.1'de yok (S-14, 15.6) |
| `print(...)` ön bilgide | `use std.io.print` zorunlu | `std.io` ön bilgide değil (S-31, 13.3) |
| `borrow self` (plan §6.5, §12.2) | `borrow self` etkin, `self` ile eşdeğer | T-31, S-02; UI (0.5) ayrım isterse genişletilir |
| `Result`/`Option` için `@must_use` | 0.1'de `@must_use` yalnızca açıkça işaretli fonksiyonlarda (W0103) | S-34, 11.9 |
| `{:?}` hata ayıklama biçimi | 0.1'de yok; `{}` (`Show`) ve `{:...}` (`Format`) var | T-44, S-41 |
| `for (p, v) in fizik.parcaciklar` (paralel diziler) | Ödünç yineleme `for p in liste`; demet deseni S-16'da açık | S-16, 12.10 |

### B.3 Bu belgenin statüsü

1. **Plan esastır.** Bu referans, planın dil kararlarını ayrıntılandıran bir taslaktır (1.2). Herhangi bir çelişkide plan kazanır ve bu belgede düzeltme açılması zorunludur.
2. **Taslak kararlar (T-01…T-61)** planın sessiz kaldığı sözdizimi ve semantik ayrıntılarıdır (18.3). 0.1 derleyicisi bunları uygular; RFC süreciyle değişebilirler.
3. **Açık sorular (S-01…S-42)** bu belgenin karar vermediği noktalardır (18.2). Dil 1.0'a kadar her biri kapatılmak zorundadır; kapatılmayan bir açık soru varsa özellik 0.1 kapsamına girmez.
4. **Sürüm işaretleri:** `[0.1]` işaretsiz içerik 0.1'dedir; `[0.2]`, `[0.3]`, `[0.4]`, `[0.5]`, `[0.6]` işaretli başlıklar ilgili sürüme ertelenmiş özelliklerdir (1.4, 16.7).
5. **Güncelleme kuralı:** Planın ilgili bölümü değiştiğinde bu ekin B.1 tablosundaki satır ve referansın ilgili bölümü aynı değişiklikte güncellenir; sapma kapanırsa B.2'den çıkarılır.
6. **Conformance:** 0.1 yayımlandığında bu belgedeki `cnt` örnekleri (Ek A dâhil) "uyumluluk testi" (conformance test) olarak derlenip koşturulur; derlenmeyen örnek, belge hatası sayılır (1.2, §18.1).
