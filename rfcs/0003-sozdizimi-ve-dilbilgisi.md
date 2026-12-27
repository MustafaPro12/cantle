# RFC 0003: Sözdizimi ve Dilbilgisi

- **Durum:** Taslak
- **Yazar(lar):** Cantle Proje Ekibi
- **Tarih:** 27 Aralık 2026
- **İlgili konular:** RFC 0002 (parametre modları), RFC 0004 (tür sistemi), Proje Planı Bölüm 5.1, 5.2, 5.4, 5.7

## Özet

Cantle'nin sözdizimi **bloklu (`{ }`)**, **noktalı virgülsüz** (satır sonu deyimi bitirir) ve **ifade odaklıdır** (blok, `if` ve `match` bir değer döndürür). Bu RFC; satır sonu kuralını, ifade/ifade-dışı ayrımını, `fn` ve `let`/`var` yazımını, `match` desenlerini, metin enterpolasyonunu, anahtar sözcükleri, kısa bir gramer taslağını ve bu kararların gerekçelerini tanımlar.

## Motivasyon

Sözdizimi bir dilin en görünür yüzüdür; ama Cantle'nin ilkesi "sözdizimi yeniliği değil, tutarlılık"tır (Proje Planı Bölüm 4, ilke 5). Üç hedef belirleyicidir:

1. **C/JS/Rust aşinalığı:** Yeni bir dil öğrenen geliştirici, parantez ve blok alışkanlığını yeniden öğrenmek zorunda kalmamalı. Girintili (indentation-based) sözdizimi kopyala-yapıştırmada ve sohbet araçlarında bozulmaya açıktır; biçimlendiricinin tek doğru biçimi dayatması girintiyle daha kırılgandır.
2. **Az gürültü:** Noktalı virgül, `return` ve geçici `let sonuc = ...` değişkenleri günlük kodu şişirir. İfade odaklı bir dil, `if`/`match`/blok sonucunu doğrudan değer olarak kullanır.
3. **Araç dostu:** Kayıpsız CST (rowan tarzı), hata kurtarma, biçimlendirici (`cantle fmt`, yapılandırmasız, satır genişliği 100), LSP ve sözdizimi vurgulayıcıları için kuralların belirsiz olmaması gerekir.

Bu RFC, Proje Planı Bölüm 5.2'deki karar tablosunu bağlayıcı kurallara çevirir ve planda örnekle gösterilen ama kuralı yazılmamış ayrıntıları (satır devamı, desenler, enterpolasyon) tanımlar.

## Kılavuz düzeyinde açıklama

### Merhaba, dünya

```cnt
// merhaba.cnt
use std.io.print

fn main() {
    let ad = "dünya"
    print("Merhaba, {ad}!")
}
```

### Blok, ifade, sonuç

```cnt
fn kategori(yas: Int) -> String {
    let etiket = if yas < 13 {
        "çocuk"
    } else if yas < 20 {
        "genç"
    } else {
        "yetişkin"
    }
    etiket
}

fn mutlak(x: Int) -> Int {
    if x < 0 { -x } else { x }     // blok değeri doğrudan dönüş değeridir
}
```

Son ifade (noktalı virgülsüz) fonksiyonun dönüş değeridir. `return` yalnızca erken çıkış içindir:

```cnt
fn ilk_pozitif(xs: List<Int>) -> Option<Int> {
    for x in xs {
        if x > 0 { return Some(x) }
    }
    None
}
```

### `let` ve `var`

```cnt
let sabit = 10            // değişmez
var sayac = 0             // değişken; açıkça yazılır
sayac += 1
let oran: Float = 0.5     // isteğe bağlı tür açıklaması
let (x, y) = (1.0, 2.0)   // demet ayrıştırma
```

### `match`

```cnt
enum Komut {
    Ekle(Kullanici),
    Sil(id: Int),
    Listele { limit: Int, sadece_aktif: Bool },
    Cikis,
}

fn uygula(k: Komut) -> String {
    match k {
        Ekle(u) if u.yas < 0   => "geçersiz yaş".to_string(),
        Ekle(u)                => "eklendi: {u.ad}",
        Sil(id)                => "silindi: {id}",
        Listele { limit, .. }  => "listeleniyor: {limit}",
        Cikis                  => "görüşürüz",
    }
}
```

### Metin enterpolasyonu

```cnt
let ad = "Cantle"
let surum = 1
print("{ad} {surum}. sürüm")           // Cantle 1. sürüm
print("Değer: {1 + 2}")                // ifade de kabul edilir
print("Hizalı: {surum:>4}")            // biçim belirteci: sağa hizalı, genişlik 4
print("Fiyat: {fiyat:.2}")             // iki ondalık
print("Kaçış: {{ ve }}")               // düz { ve }
```

### Fonksiyon ve metot

```cnt
pub fn toplam<T: Alan>(seyler: List<T>) -> Float {
    var toplam = 0.0
    for s in seyler { toplam += s.alan() }
    toplam
}

impl Nokta {
    fn uzaklik(self, diger: Nokta) -> Float { /* ... */ }
    fn tasi(inout self, dx: Float, dy: Float) { self.x += dx; self.y += dy }
}
```

Bir fonksiyonun son parametresi kapanışsa, çağrıda parantez dışına "sonda lambda" (trailing lambda) yazılabilir; arayüz DSL'i bu kuralın üzerine kurulur ve dil için özel bir sözdizimi eklenmez:

```cnt
Column(gap: 12, padding: 16, style: .kart) {
    Text("Sayaç: {self.adet.value}", style: .baslik)
    Row(gap: 8) {
        Button("+", on_click: || self.adet.update(|n| n + 1))
    }
}
```

### Testler dile gömülüdür

```cnt
test "nokta toplamı" {
    let p = Nokta(x: 1.0, y: 2.0)
    expect p.x + p.y == 3.0
}

bench "nokta oluşturma" {
    Nokta(x: 1.0, y: 2.0)
}
```

## Ayrıntılı tasarım

### 1. Satır sonu kuralı (noktalı virgül yok)

**Kural:** Bir deyim, satır sonunda biter; noktalı virgül gerekmez ve dilin gramerinde yoktur. Bir satır sonu, aşağıdaki durumlardan biri geçerliyse **deyim ayırıcı sayılmaz** (satır devam eder):

1. Satır, deyimi bitiremeyecek bir belirteçle bitiyorsa: ikili operatör (`+ - * / % == != < <= > >= && || ?? = += -= *= /= %= => -> : , . ?`), açık ayraç (`( [ {`), `|` (kapanış parametreleri), `with`, `if` (guard bağlamında), `else`.
2. Sonraki satır bir "devam belirteci" ile başlıyorsa: `.` (zincirleme çağrı), ikili operatör (`+ - * / % == != < <= > >= && ||`), `??`, `) ] }`, `else`, `,`.
3. Açık bir ayraç (`( [ {`) kapanmadıysa satır sonu yok sayılır; kapanmamış ayraç içindeki satır sonları ayırıcı değildir.
4. `match` içinde her kol `=>` ifadesiyle biter; kollar arasında virgül gerekmez (isteğe bağlı virgül kabul edilir, biçimlendirici kaldırır).

Örnekler:

```cnt
let toplam = 1 + 2 +
    3 + 4                          // 1. kural: `+` ile bitiyor

let uzunluk = noktalar
    .iter()
    .filter(|p| p.x > 0.0)
    .count()                       // 2. kural: `.` ile başlıyor

let dizi = [
    1,
    2,
    3,
]                                 // 3. kural: köşeli parantez kapanmadı

if x > 0 {
    "pozitif"
} else {
    "değil"
}                                  // `}` + `else` aynı satırda ya da satır başında
```

**Kapanış kuralı:** Bir satırın sonundaki `}` ifadenin sonudur; `} else {` yazmak ya da `else`'i sonraki satırda yazmak ikisi de geçerlidir; biçimlendirici `} else {` biçimini dayatır.

**Neden noktalı virgül tamamen yok?** "İsteğe bağlı noktalı virgül" (JS, Go) iki biçim yaratır ve stil tartışmasına yol açar. Cantle'de tek doğru biçim vardır: noktalı virgül yok. (Plan Bölüm 16.5'teki Python köprüsü örneğinde görülen tek `;` yazım hatasıdır; dil referansında düzeltilecektir — bkz. "Açık noktalar".)

**Yapısal değişmez (struct literal) belirsizliği:** `if`, `while`, `for` koşulunda çıplak struct literali `{` ile blok başlangıcını karıştırır (`if Nokta { x: 1 } == p`). Rust'taki kural geçerlidir: koşul bağlamında struct literali parantez içine alınmalıdır (`if (Nokta { x: 1 }) == p`). Eşitlik ve çağrı bağlamlarında bu kısıt yoktur.

### 2. İfade odaklılık

- **Her blok bir ifadedir.** `{ deyim...; son_ifade }` bloğunun değeri son ifadedir; son ifade `;` ile bitmez (zaten `;` yoktur) ve blok `()` dışında bir tür üretir.
- **`if` bir ifadedir.** `if` dalı varsa ve `else` yoksa türü `()`'dir; iki dalı varsa iki dalın türü birleşmelidir (birbirine dönüşen türler: aynı tür ya da `Never`). `if` değer olarak kullanılmıyorsa deyim gibi yazılır.
- **`match` bir ifadedir.** Tüm kollar aynı türe sahip olmalıdır; `Never` dönen kol (`return`, `panic(...)`) her türle uyumludur.
- **`return` erken çıkıştır.** Dönüş türü `()` olan fonksiyonda `return` tek başına yazılır. `return` ifadesinin türü `Never`'dır.
- **Deyimler:** `let`, `var`, atama (`=`, `+=`...), `while`, `for`, `loop`, `break`, `continue` ve blok sonunda değeri olmayan ifadeler deyimdir. Bir ifadenin değeri `()` değilse ve deyim olarak kullanılıyorsa değeri atılır; `@must_use` türlerinde bu uyarıdır (RFC 0005).
- **Atama bir ifade değildir** (değeri yoktur); `a = b = c` yazılamaz.

### 3. `fn` ve `impl` yazımı

```cnt
@noalloc
pub fn matmul_add<const M: Nat, const K: Nat, const N: Nat>(
    a: Tensor<Float32, [M, K]>,
    b: Tensor<Float32, [K, N]>,
    c: Tensor<Float32, [M, N]>,
) -> Tensor<Float32, [M, N]> {
    /* ... */
}
```

- Biçim: `[öznitelikler] [pub] fn ad[<generikler>](parametreler) [-> Dönüş] [with efektler] { gövde }`.
- **Parametre:** `[mod] ad: Tür`. Mod `let` (varsayılan, yazılabilir), `inout` ya da `sink`'tir (RFC 0002). Alıcı ilk parametredir: `self`, `inout self`, `sink self`.
- **Dönüş türü** `->` ile yazılır; gövde `()` döndürüyorsa yazılmaz.
- **Generik parametreler** `<T: Kısıt + Kısıt2, U, const N: Nat>` biçimindedir; kısıtlar `:` sonrası `+` ile birleşir.
- **Son virgül** parametre listelerinde, argümanlarda, dizi ve struct literalinde serbesttir; biçimlendirici çok satırlı listelerde son virgülü korur.
- **Metotlar** `impl Tür { ... }` ve `impl Arayüz for Tür { ... }` bloklarındadır.
- **Yerel fonksiyon** 0.1'de yoktur; iç içe kapanışlar vardır. (0.3'te değerlendirilebilir.)
- **`extern "c" fn`** yalnızca C ABI bildirimleri için kullanılır (Proje Planı Bölüm 16.3).

### 4. Çağrı, struct ve enum yazımı

- **Konumsal argümanlar** önce gelir: `alan(Daire(1.0))`.
- **Adlandırılmış argümanlar** konumsallardan sonra `ad: değer` biçiminde yazılır: `Tensor.randn(seed: 0)`, `Button("+", on_click: ...)`. Adlandırılmış argümanlar parametre sırasından bağımsız yazılabilir.
- **Struct literali** alan adlarıyla yazılır: `Nokta(x: 0.0, y: 0.0)`; kısa alan yazımı `Nokta { x, y }` aynı adlı değişkenlerden alan doldurur. `..diger` ile kalan alanlar kopyalanabilir (0.1'de `@derive(Clone)` gerektirir).
- **Enum varyantı:** konumsal `Daire(1.0)`, adlandırılmış `Sil(id: 3)` ya da struct benzeri `Listele { limit: 10, sadece_aktif: true }`. Varyant adı bağlamdan biliniyorsa (ör. `style: .kart`) nokta kısaltması kullanılabilir.
- **Dizinleme** `x[i]` (0 tabanlı), **alan erişimi** `x.alan`, **aralık** `0..<n` (hariç) ve `0..=n` (dahil).
- **Kapanış** `|a, b| ifade` ya da `|a, b| { ... }`; parametresiz `|| ifade`; türler bağlamdan çıkarılır, gerekirse `|x: Int| ...` yazılır.

### 5. `match` desenleri ve kapsayıcılık

Desteklenen desenler (0.1):

| Desen | Örnek |
|---|---|
| Joker | `_` |
| Bağlama | `x` |
| Sabit | `0`, `"evet"`, `true` |
| Enum varyantı | `Ekle(u)`, `Sil(id)` |
| Struct deseni | `Listele { limit, .. }`, `Nokta { x: 0.0, y }` |
| Demet deseni | `(a, b)` |
| Veya deseni | `1 \| 2 \| 3`, `Ok(_) \| Err(Timeout)` |
| Aralık deseni | `0..<10`, `'a'..='z'` |
| Bağlayıcı `@` | `n @ 1..<10` |
| `if` guard | `Ekle(u) if u.yas < 0 => ...` |
| Tip testi | `x: Int => ...` (0.2'de `any` ile birlikte genişler) |

- **Kapsayıcılık zorunludur.** Eksik varyant derleme hatasıdır (`E0402`); derleyici eksik desenleri örneklerle listeler. Joker `_` kapsayıcılığı sağlar.
- **Erişilebilirlik (reachability) denetimi:** Önceki bir kol tarafından kapsanan bir kol uyarıdır (`W0401`).
- **`if let` ve `while let`:** `if let Some(e) = c.ebeveyn.upgrade() { ... }`; `while let Some(x) = yigin.pop() { ... }`. Bunlar `match`'in tek kollu kısayoludur.
- **Taşıma ve desen:** `match k` sahipliği alır (taşıma) ya da `match &k` ödünçle eşler. 0.1'de desen içindeki bağlamalar kopya/taşıma ile yapılır; ödünç bağlama (`ref`) 0.3'te değerlendirilecektir. Bu yüzden büyük enumlarda `match &k` ve iç alanları ödünç okuyan desenler (kopya olmayan alanlar için) 0.1'de sınırlıdır.

### 6. Metin enterpolasyonu

- Metin sabitleri çift tırnaklıdır: `"..."`; kaçışlar `\n`, `\t`, `\"`, `\\`, `\u{1F600}`.
- `{ifade}` bir ifadeyi biçimlendirip metne gömer. İfade tam bir ifade olabilir: `"{a.uzaklik(b)}"`, `"{1 + 2}"`.
- Biçim belirteci `:` sonrası yazılır: `"{x:>8.2}"` (dolgu/hizalama, genişlik, hassasiyet). Biçimlendirme `Format`/`Show` arayüzünü kullanır (Proje Planı Bölüm 15.1).
- Düz `{` ve `}` için `{{` ve `}}` yazılır.
- **Tür güvenliği:** Enterpolasyon `Format` (ya da `Show`) uygulayan değerleri kabul eder; uygulamayan bir tür `E0410` hatası verir. `@derive(Show)` kullanıcı türleri için bunu sağlar.
- **Sinyal entegrasyonu (Cantle UI):** `Text("Sayaç: {self.adet.value}")` içinde `Signal.value` okuması, metin düğümünün sinyale abone olmasını sağlar (Proje Planı Bölüm 12.3). Bu bir kütüphane davranışıdır; dilin enterpolasyon kuralı değişmez.
- **Dizeler değişmezdir:** `String` UTF-8'dir ve değer türüdür; birleştirme `+` yerine `StringBuilder` ya da `.to_string()` ile yapılır (0.1'de `"a" + b` desteklenmez; bellek/CoW maliyeti görünür olsun diye).

### 7. Yorumlar ve belge yorumları

- `//` satır yorumu; `///` belge yorumu (sonraki öğeye bağlanır, `cantle doc` üretir).
- `/* ... */` blok yorumu; **iç içe geçebilir** (`/* dış /* iç */ dış */`).
- `@fmt(ignore)` bir öğenin biçimlendirilmesini kapatır.

### 8. Anahtar sözcükler

**0.1'de etkin anahtar sözcükler:**

`fn`, `let`, `var`, `struct`, `enum`, `interface`, `impl`, `for`, `in`, `while`, `loop`, `break`, `continue`, `if`, `else`, `match`, `return`, `use`, `mod`, `pub`, `self`, `test`, `bench`, `expect`, `true`, `false`, `inout`, `sink`, `unsafe`, `extern`, `const`, `type`, `as`, `with`.

Not: `Never` bir tür adıdır, anahtar sözcük değildir. `where` 0.1'de kullanılmaz; ileri sürümler için ayrılmıştır.

**İleri sürümler için ayrılmış (0.1'de tanımlayıcı olarak kullanılamaz):**

`async`, `await`, `actor`, `region`, `grad`, `par`, `yield`, `macro`, `move`, `spawn`, `defer`, `borrow`.

**Bağlamsal (anahtar değil, yalnızca belirli konumda anlamlı):** `reduce` (`par for ... reduce`), `from`, `auto`, `get`, `set`.

**Olmayanlar:** `null`/`nil` dilde yoktur (`Option<T>`); `true`/`false` sabittir; `void` yoktur (`()`); `class` yoktur (`struct`).

### 9. Adlandırma kuralları

| Öğe | Kural | Örnek |
|---|---|---|
| Tür, arayüz, enum varyantı | `CamelCase` | `Nokta`, `Alan`, `Daire` |
| Fonksiyon, metot, değişken, alan | `snake_case` | `uzaklik`, `sadece_aktif` |
| Sabit | `UPPER_SNAKE` | `PI`, `EN_FAZLA` |
| Generik parametre | Kısa büyük harf ya da `CamelCase` | `T`, `K`, `V`, `B` |
| Dosya ve modül | `snake_case.cnt` | `kare_adimi.cnt` |
| Öznitelik | `@snake_case` | `@noalloc`, `@must_use` |

`cantle lint` adlandırma uyarılarını (`L0101`–`L0104`) verir; `cantle fmt` adları değiştirmez. Standart kütüphane API'leri İngilizcedir; kullanıcı kodu kendi dilinde adlandırabilir (Türkçe tanımlayıcılar geçerlidir; Unicode harfler kabul edilir).

### 10. Kısa gramer taslağı (EBNF benzeri)

```ebnf
dosya      = { öğe } ;
öğe        = { öznitelik } [ "pub" ] ( fn | struct | enum | interface | impl | mod | use | test | bench | const ) ;
fn         = "fn" ad [ generikler ] "(" [ parametre { "," parametre } [ "," ] ] ")" [ "->" tür ] [ efektler ] blok ;
parametre  = [ "let" | "inout" | "sink" ] ( "self" | ad ":" tür ) ;
blok       = "{" { deyim } [ ifade ] "}" ;
deyim      = let | var | atama | while | for | loop | if_deyim | match_deyim | ifade ;
let        = "let" desen [ ":" tür ] "=" ifade ;
var        = "var" desen [ ":" tür ] "=" ifade ;
ifade      = öncelikli_ifade { ikili_op öncelikli_ifade } ;
öncelikli_ifade = sayı | metin | "true" | "false" | yol | "(" [ ifade { "," ifade } ] ")"
                | "[" [ ifade { "," ifade } [ "," ] ] "]" | struct_literali | enum_literali
                | kapanış | blok | if_deyim | match_deyim | "return" [ ifade ] | "break" [ ifade ] | "continue"
                | ifade "." ad [ çağrı ] | ifade "[" ifade "]" | ifade "?" | ifade "!" ;
çağrı      = "(" [ argüman { "," argüman } [ "," ] ] ")" [ blok ] ;   // blok = sonda lambda
argüman    = ifade | ad ":" ifade ;
match_deyim = "match" ifade "{" { kol } "}" ;
kol        = desen [ "if" ifade ] "=>" ( ifade | blok ) [ "," ] ;
for        = "for" desen "in" ifade [ "reduce" ifade ] blok ;
```

Bu taslak dilbilgisi tam değildir; amacı belirsizlikleri (satır sonu, sonda lambda, struct literali) görünür kılmaktır. Kesin gramer `docs/reference/grammar.ebnf` dosyasında bakıma alınacaktır.

### 11. Tasarım gerekçeleri (özet)

| Karar | Gerekçe | Bedeli |
|---|---|---|
| Bloklu `{ }` | C/JS/Rust aşinalığı; kopyala-yapıştır ve sohbet araçlarında dayanıklı | Girintili dillerin kısalığından feragat |
| Noktalı virgül yok | Tek doğru biçim; stil tartışması yok | Uzun ifadelerde satır devamı kurallarını bilmek gerekir |
| İfade odaklı | Daha az `return` ve geçici değişken | `if`/`match` tür birleşimi hata mesajlarını karmaşıklaştırabilir |
| `let`/`var` | Varsayılan değişmezlik; niyet açık | `var` yazma yükü |
| Yerel tür çıkarımı | Kısa kod; hızlı artımlı derleme | Fonksiyon imzaları açık yazılmalı |
| `match` kapsayıcı | Unutulan varyant yok | Küçük enum değişiklikleri birçok kolu etkiler |
| `0..<n` / `0..=n` | Hariç/dahil net | Diğer dillerden farklı (`..` vs `..=`) |
| `@öznitelik` | Meta veri dilin içinde, ayrı sözdizimi yok | Öznitelik çoğalırsa dil yüzeyi genişler |
| Sonda lambda | Arayüz DSL'i için ayrı sözdizimi gerekmez | Koşulda struct literali belirsizliği yaratır |

## Dezavantajlar

- **Satır sonu duyarlılığı.** Noktalı virgülsüz dillerde uzun ifadelerin bölünmesi kurallara bağlıdır; yanlış yerde satır sonu farklı ayrıştırma üretebilir. Biçimlendirici ve LSP bunu büyük ölçüde telafi eder, ama hata mesajlarının "beklenmeyen satır sonu" durumunu iyi anlatması gerekir.
- **Gramer belirsizlikleri.** Sonda lambda (`foo(a) { ... }`) ile blok takip eden `if`/`while` arasındaki ayrım bağlam gerektirir; koşulda struct literali kısıtı da bir sürtünmedir.
- **`let`/`var` ve mod anahtar sözcüklerinin yoğunluğu.** C++/Python'a alışkın geliştirici için `var`, `inout`, `sink` ek gürültüdür.
- **İfade odaklılık hata mesajlarını zorlaştırır.** `if` dallarının tür uyumsuzluğu, blok sonu değerinin beklenmedik türü gibi hatalar yeni başlayana soyut gelebilir; tanı kültürü bu yükü taşımalıdır.
- **Enterpolasyonun `Format` bağımlılığı.** `Show` türetilmemiş bir türü yazdırmak derleme hatasıdır; hızlı prototiplemede ek `@derive(Show)` gerekir.
- **Geriye dönük uyumluluk:** 0.1'den önce sözdizimi değişebilir; 1.0'dan sonra kırıcı değişiklik yalnızca edition iledir.

## Alternatifler

1. **Girintili sözdizimi (Python/Hylo tarzı).** Kısa ve temizdir; ama kopyala-yapıştır, sekmeye duyarlılık ve biçimlendirici kırılganlığı getirir. Reddedildi.
2. **Noktalı virgül zorunlu (C/Rust tarzı).** Belirsizlik yoktur; ama gürültü ve stil tartışması (son `;` kuralı) getirir. Reddedildi.
3. **İsteğe bağlı noktalı virgül (Go/JS tarzı).** İki biçim ve ASI benzeri karanlık köşeler yaratır. Reddedildi.
4. **Tamamen ifade (her şey ifade, `if` zorunlu değer).** Tutarlıdır ama `()` dönen kontrol akışını okunaksızlaştırır. Reddedildi; Cantle'de `if`/`match` hem deyim hem ifadedir.
5. **Süslü parantez yerine `end` anahtar sözcüğü (Lua/Ruby tarzı).** Satır sonu belirsizliğini azaltır ama aşinalık ve kısalık kaybı getirir. Reddedildi.
6. **Sözdizimi makroları / özel DSL blokları.** Arayüz DSL'i için özel sözdizimi (ör. JSX benzeri) cazipti; sonda lambda ile aynı sonuç daha az yenilikle elde edilir. Reddedildi.

## Geçiş planı

- **0.1:** Bu RFC'deki sözdiziminin tamamı (test/bench/expect dahil). Gramer `docs/reference/grammar.ebnf` olarak yayımlanır; `cantle fmt` tek doğru biçimi uygular (satır genişliği 100).
- **0.2:** `any` ile tip testi desenleri; sözdizimi değişikliği yoksa edition gerekmez.
- **0.3:** `async`/`await`, `region`, `for x in &xs` dışındaki yineleme biçimleri; `ref` bağlamaları değerlendirilir.
- **1.0 sonrası:** Sözdizimi değişiklikleri yalnızca edition ile; eski edition kodları derlenmeye devam eder.

### Açık noktalar

- Proje Planı Bölüm 16.5'teki Python köprüsü örneğinde bir satır sonunda `;` vardır (`kayip.attr("backward")?.call([])?;`). Bu RFC'ye göre noktalı virgül dilde yoktur; örnek düzeltilecektir.
- `where` anahtar sözcüğü 0.1'de kullanılmaz; kısıtlar `<T: Kısıt>` biçiminde yazılır. Karmaşık kısıtlar için `where` 0.3'te değerlendirilecektir.
- `for x in &xs` sözdizimi RFC 0002'de önerilmiştir; bu RFC onu yineleme kuralı olarak kabul eder.
