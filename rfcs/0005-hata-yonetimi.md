# RFC 0005: Hata Yönetimi

- **Durum:** Kabul edildi (0.1 taslağı) — 27 Aralık 2026
- **Yazar(lar):** Cantle Proje Ekibi
- **Tarih:** 27 Aralık 2026
- **İlgili konular:** RFC 0004 (tür sistemi), RFC 0001 (bellek modeli), Proje Planı Bölüm 5.6, 7.1, 15.2

## Özet

Cantle'de istisna (exception) yoktur. Beklenen başarısızlıklar `Result<T, E>` ile **değer olarak** döner; "değer yokluğu" `Option<T>` ile temsil edilir. `?` operatörü `Result` ve `Option` üzerinde erken dönüşü kısaltır; `@must_use` kullanılmayan sonuçları uyarıya çevirir; `panic` yalnızca programlama hatası (bug) içindir. Bu RFC `?`'ın kurallarını, `@must_use`'ı, panik politikasını, hata türlerinin tasarımını, `From` benzeri dönüşüm taslağını ve kütüphane API ilkelerini tanımlar.

## Motivasyon

İstisnalar gizli kontrol akışıdır: bir fonksiyonun hata fırlatıp fırlatmadığı imzasında görünmez; `catch` blokları hangi hataları yakaladığını tür düzeyinde söylemez; yığın çözülmesi (stack unwinding) maliyeti ve `finally`/`Drop` etkileşimleri karmaşıktır. Go tarzı `if err != nil` ise açıktır ama gürültülüdür ve hata bağlamını taşımak elle yapılır.

Cantle, Rust'ın değer tabanlı modelini alır ve iki noktada sadeleştirir:

- **Tek operatör:** `?` hem `Result` hem `Option` üzerinde çalışır; hata dönüşümü `From` benzeri bir arayüzle (taslak, 0.2) yapılır.
- **Panik bir hata değildir:** `panic` yalnızca "buraya asla gelinmemeli" durumları içindir ve kütüphane API'sinde yer almaz.

Amaç, hata yolunun **görünür, tipli ve maliyetsiz** olmasıdır: `Result` sıfır maliyetli bir enumdur (başarı yolu ek iş yapmaz), hata yolu nadir olduğu için `#[cold]` benzeri bir düzenle yerleştirilir.

## Kılavuz düzeyinde açıklama

### `Result` ve `Option` ile günlük kod

```cnt
use std.fs
use std.io.print

fn ilk_satir(yol: String) -> Result<String, FsError> {
    let icerik = fs.read_to_string(yol)?      // hata olursa erken döner
    let satir = icerik.lines().next().unwrap_or("")
    Ok(satir.to_string())
}

fn main() {
    match ilk_satir("notlar.txt") {
        Ok(s)  => print("İlk satır: {s}"),
        Err(e) => print("Okunamadı: {e}"),
    }
}
```

### `?` ile birleştirme ve bağlam ekleme

```cnt
fn ayarlari_yukle(yol: String) -> Result<Ayarlar, AyarlarHatasi> {
    let metin = fs.read_to_string(yol).context("ayarlar okunamadı")?
    let ayarlar = parse_ayarlar(metin)?            // ParseError -> AyarlarHatasi (From, 0.2)
    if ayarlar.port == 0 {
        return Err(AyarlarHatasi::GecersizPort)
    }
    Ok(ayarlar)
}
```

### `Option` ile "yok" durumu

```cnt
fn ilk_pozitif(xs: List<Int>) -> Option<Int> {
    for x in xs {
        if x > 0 { return Some(x) }
    }
    None
}

fn kullanici_adi(kullanicilar: Map<Int, String>, id: Int) -> Option<String> {
    let ad = kullanicilar.get(id)?          // None ise erken dön
    if ad.bos_mu() { None } else { Some(ad.clone()) }
}
```

### `panic` yalnızca bug içindir

```cnt
fn dilim_ortasi(xs: List<Int>) -> Int {
    if xs.len() == 0 {
        panic("dilim_ortasi boş liste ile çağrıldı: çağıranın hatası")
    }
    xs[xs.len() / 2]
}
```

### `@must_use`

```cnt
@must_use
fn dosyayi_sil(yol: String) -> Result<(), FsError> { /* ... */ }

fn main() {
    dosyayi_sil("gecici.tmp")          // W0601: sonuç kullanılmadı
    let _ = dosyayi_sil("gecici.tmp")  // bilinçli yok sayma
}
```

## Ayrıntılı tasarım

### 1. `Option<T>` ve `Result<T, E>`

`core` içinde sıradan enumlar olarak tanımlıdır:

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

- **Sıfır maliyet:** `Option<*T>` ve `Option<Shared<T>>` gibi işaretçi içeren seçenekler niş (niche) optimizasyonuyla işaretçi boyutuna sığar; `Result<T, E>` başarı yolunda ek tahsis yapmaz. `Result` bir enum olduğu için `match` kapsayıcılığına tabidir: `Ok` ve `Err` ikisi de ele alınmadan geçilemez.
- **`Option` ve `Result` `@must_use`'tur.** Değerleri atılmak üzere kullanılırsa `W0601` uyarısı çıkar (bkz. §5).
- **Yöntemler:** `map`, `map_err`, `and_then`, `or_else`, `unwrap_or`, `unwrap_or_else`, `ok_or`, `ok_or_else`, `is_some`, `is_none`, `is_ok`, `is_err`, `as_ref` (0.1'de `let` ödünç döndürür, ödünç saklanamaz). `unwrap()` ve `expect("...")` vardır ama kütüphane kodunda `cantle lint` `L0301` uyarısı verir.

### 2. `?` operatörü

`?`, bir ifadenin sonuna yazılır ve şu anlama gelir: *başarılıysa değeri ver, başarısızsa bulunduğum fonksiyondan erken dön.*

**Kurallar:**

1. **`Result` üzerinde:** `e: Result<T, E>` ifadesi `e?` olarak kullanıldığında bulunduğu fonksiyon `Result<_, E2>` döndürmelidir.
   - **0.1:** `E` ile `E2` aynı tür olmalıdır. Hata türleri farklıysa dönüşüm elle yapılır (`map_err`).
   - **0.2 (taslak):** `E: Into<E2>` (yani `E2: From<E>`) ise otomatik dönüşüm yapılır (bkz. §4).
   - Desugaring: `match e { Ok(v) => v, Err(hata) => return Err(donusum(hata)) }`.
2. **`Option` üzerinde:** `o: Option<T>` ifadesi `o?` olarak kullanıldığında bulunduğu fonksiyon `Option<_>` döndürmelidir; `None` ise `return None`.
3. **Karıştırma yoktur.** `Result` döndüren fonksiyonda `Option`'a `?` uygulamak derleme hatasıdır (`E0603`); `o.ok_or(Hata::Yok)?` ile açıkça dönüştürülür. `Option` döndüren fonksiyonda `Result`'a `?` uygulamak da hatadır; `.ok()?` ile `Option`'a çevrilir (hata bilgisi bilinçli olarak atılır).
4. **Dönüş türü `Result<T, E>` ya da `Option<T>` olmalıdır.** `()` döndüren fonksiyonda `?` kullanılamaz (`E0602`).
5. **Kapanışlarda:** `?` kapanışın dönüş türüne göre çalışır; kapanış `Result` döndürmüyorsa `?` kullanılamaz. Bu yüzden `map(|x| ...)` içinde `?` kullanmak için kapanışın `Result` döndürmesi gerekir (`map` yerine `map_result`/döngü kullanılır).
6. **`main` içinde:** `fn main() -> Result<(), E>` yazılabilir; `E: Show` ise `Err` yazdırılır ve süreç 1 koduyla çıkar. Bu, küçük CLI araçlarında `?`'ı doğrudan kullanmayı sağlar.
7. **`@noalloc` içinde:** `?` kendisi tahsis yapmaz; ancak hata değerinin oluşturulması (ör. `String` içeren bir hata) tahsis ediyorsa `@noalloc` ihlali olur. `@noalloc` fonksiyonlar tahsissiz hata türleriyle (`u32` kod, enum) çalışmalıdır.
8. **Değerlendirme sırası:** `?` soldan sağa değerlendirmede normal operatör gibi çalışır; zincirleme `f()?.g()?.h()` soldan sağa kısa devre yapar.

```cnt
// 0.1'de hata türleri aynı olmalı:
fn sayi_oku(s: String) -> Result<Int, ParseError> {
    let n = s.parse_int()?       // ParseError
    Ok(n)
}

// Farklı hata türü: 0.1'de map_err, 0.2'de From ile:
fn ayar_oku(s: String) -> Result<Int, AyarHatasi> {
    let n = s.parse_int().map_err(AyarHatasi::Sayi)?
    Ok(n)
}
```

### 3. `panic`

- **Tanım:** `panic("mesaj")` ve `panic_show(x)` (değeri `Show` ile yazdırır) programı durdurur. Panik bir hata değildir; yakalanmak için değil, programlama hatasını erken ve gürültülü biçimde ortaya çıkarmak içindir.
- **Panik politikası:**
  - **Debug derlemesi:** panik yığını çözer (unwind), etkin kapsamlardaki `Drop`'lar çalışır, geri izleme (`CANTLE_BACKTRACE=1`) basılır ve süreç 101 koduyla çıkar.
  - **Release derlemesi (varsayılan):** `panic = "abort"`; `Drop` çalışmaz, süreç doğrudan sonlanır. Bu, ikili boyutunu ve landing pad maliyetini azaltır. Manifest'te `panic = "unwind"` seçilebilir.
- **Panik ayırma gerektirmez:** `@noalloc` fonksiyonlar panikleyebilir (mesaj statik metindir; biçimlendirme panik yolunda yapılır).
- **Yakalama yoktur:** 0.1'de Cantle kodunda panik yakalama API'si yoktur (`catch_unwind` benzeri bir şey dilde değil, FFI sınırında Rust/C++ tarafında kullanılır). `Result` ile kurtarılabilir hatalar, `panic` ile kurtarılamaz hatalar ayrılır.
- **Paniklenebilir yerleşik işlemler:** Sınır dışı dizin erişimi (`xs[i]`, `xs.get(i)` güvenli alternatiftir), sıfıra bölme, tam sayı taşması (debug), `unwrap()`/`expect()` `None`/`Err` üzerinde. Bunlar belgelenir; `@no_panic` (0.5) bu işlemleri de yasaklayacaktır.
- **Kütüphane kuralı:** Genel API'lerde `panic` yalnızca sözleşme ihlali için (ör. "boş liste kabul edilmez" ön koşulu) ve belgelenmiş biçimde kullanılır. Beklenen her başarısızlık `Result` döner.

### 4. Hata türleri ve `From` benzeri dönüşüm (taslak)

**Hata türü nedir?** `Error` arayüzünü (taslak, 0.2) uygulayan herhangi bir türdür. 0.1'de standart kütüphane hataları kendi enumlarıdır (`FsError`, `ParseError`, `IoError`...) ve `Show` uygular.

```cnt
// Taslak (0.2) — Error ve From arayüzleri
interface Error: Show {
    fn message(self) -> String
    fn kaynak(self) -> Option<Box<any Error>> { None }   // `any` 0.2'de gelir
}

interface From<T> {
    fn from(x: T) -> Self
}
```

- **`From<T>` (taslak):** Bir hata türü, başka bir hata türünden `From` ile üretilebiliyorsa `?` otomatik dönüştürür. Yetim (coherence) kuralı geçerlidir: `impl From<ParseError> for AyarHatasi` yalnızca `AyarHatasi` ya da `ParseError` bu pakette tanımlıysa yazılabilir. Bu, kütüphanelerin birbirinin hata türlerine dönüşüm eklemesini engeller; köprü hata türleri (`PyError`, `FsError`) için bu sınır bilinçlidir.
- **0.1 durumu:** `From` ve `Error` arayüzleri **taslaktır**; 0.1'de `?` yalnızca aynı hata türüyle çalışır. `From` dönüşümleri 0.2'de, `Error` arayüzü 0.2'de (`any` ile birlikte) gelir. Bu RFC'deki taslak, 0.2'de kabul edilecek RFC'nin başlangıç noktasıdır.
- **Bağlam ekleme:** `Result::context(self, mesaj: String) -> Result<T, BaglamliHata<E>>` (0.2, taslak) hataya çağrı zincirini koruyan bir bağlam ekler. 0.1'de `map_err` ile elle sarmalanır.
- **Hata türü tasarımı:**
  - **Kurtarılabilir varyantlar enumdur:** `enum AyarlarHatasi { Yok, GecersizPort, Sayi(ParseError) }`.
  - **Opak hatalar struct'tır:** dışarıya varyant açmayan kütüphaneler `pub struct HttpHatasi { ... }` döndürür; iç yapı gizlidir, `Show` ve `Eq` uygulanır.
  - **`String` hata türü değildir:** mesaj metni hata değil, hata türünün `Show` çıktısıdır. `Result<T, String>` kullanmak `cantle lint` uyarısıdır (`L0302`).
  - **Hata türleri `Eq` uygulamalıdır** (test edilebilirlik için) ve `Show` ile insan okunur mesaj verir.
  - **Bellek:** hata türleri küçük tutulur (enum boyutu `Result<T, E>`'nin her dönüşünü etkiler). Büyük bağlam gerekirse `Box` ile ayrılır; `@noalloc` yollarında tahsissiz hata türleri kullanılır.

### 5. `@must_use`

- **Anlamı:** İşaretli fonksiyonun dönüş değeri ya da işaretli türün değeri, ifade deyimi olarak atılırsa derleyici uyarı verir (`W0601`).
- **Uygulanma:** `@must_use fn ...` fonksiyona; `@must_use enum ...` / `@must_use struct ...` türe konur. `Result<T, E>` ve `Option<T>` `core` içinde `@must_use` olarak tanımlıdır; bu yüzden `?` ya da `match` ile tüketilmeleri beklenir.
- **Susturma:** `let _ = deger` bilinçli atmayı belgeler; `_ = deger` aynı anlamdadır. `cantle lint` susturulmuş atmaları raporlamaz.
- **Kapsam:** `@must_use` bir uyarıdır, hata değildir; `cantle build` başarılı olur. CI'da `cantle lint --deny W0601` ile hata gibi davranması istenebilir.
- **Gerekçe:** `Result`'ı yok saymak sessiz hata yutmanın en yaygın yoludur; `@must_use` bunu görünür kılar.

### 6. Kütüphane API ilkeleri

1. **Beklenen başarısızlık `Result`'tır.** Dosya yok, ağ kesildi, ayrıştırma hatası, geçersiz girdi: hepsi `Result`.
2. **Programlama hatası `panic`'tir.** Ön koşul ihlali (boş koleksiyon, geçersiz aralık) panikleyebilir; ama bunu belgelemek ve mümkünse tip sistemiyle imkânsız kılmak (`NonEmptyList<T>` gibi) esastır.
3. **`unwrap` kütüphane kodunda yoktur.** Örneklerde ve testlerde serbesttir; kütüphanede `L0301` uyarısı verir.
4. **Hata türleri zengin ama küçüktür.** Her hata varyantı çağıranın farklı davranabileceği bir durumu temsil eder; "başka hata" için tek bir opak varyant yeterlidir.
5. **Hata mesajları eyleme dönüktür.** "Geçersiz giriş" değil, "port 0 olamaz (1–65535 arası olmalı)".
6. **`?` dostu API'ler.** Fonksiyonlar tek bir hata türü döndürür; dönüşümler `From` ile (0.2) ya da `map_err` ile açık yapılır.
7. **Kaynak sızıntısı olmaz.** `Result` hata dönse bile `Drop` etkin kapsamdaki kaynakları kapatır; `defer`/`finally` gerekmez.
8. **Test edilebilirlik:** Hata türleri `Eq` uygular; testler `expect sonuc == Err(...)` yazabilir.
9. **FFI sınırı:** Yabancı istisnalar köprüde `Result`'a çevrilir (Proje Planı Bölüm 16.9); Cantle panikleri FFI sınırından geçmez (süreç sonlanır).
10. **Belge:** Her `Result` döndüren fonksiyonun dokümantasyonu hangi `Err` durumlarını döndürdüğünü listeler; `cantle doc` bunu `# Hatalar` bölümü olarak bekler.

### 7. Tanı kodları

| Kod | Anlam | Örnek mesaj |
|---|---|---|
| `E0601` | `?` dönüş türü uyumsuz | "`?` burada kullanılamaz: fonksiyon `()` döndürüyor" |
| `E0602` | `?` için dönüş türü `Result`/`Option` değil | "`?` yalnızca `Result` ya da `Option` döndüren fonksiyonda kullanılır" |
| `E0603` | `?` tür karışıklığı | "`Option` üzerinde `?`, `Result` döndüren fonksiyonda kullanılamaz; `.ok_or(...)` deneyin" |
| `E0604` | Hata türü dönüşümü yok (0.2) | "`ParseError`'dan `AyarHatasi`'na `From` yok; `map_err` kullanın" |
| `W0601` | `@must_use` sonucu atıldı | "`dosyayi_sil(...)` sonucu kullanılmadı; `Result` hata taşıyabilir" |
| `L0301` | Kütüphane kodunda `unwrap` | "`unwrap()` panikleyebilir; `?` ya da `unwrap_or` düşünün" |
| `L0302` | `Result<T, String>` | "hata türü olarak `String` yerine enum/struct kullanın" |

## Dezavantajlar

- **`Result` her yerde görünür.** Basit betiklerde bile dosya okuma `Result` döner ve `?`/`match` yazmak gerekir. Bu, gizli istisnaların rahatlığından feragattir.
- **Hata türü çoğalması.** Her modülün kendi hata enumu olması, farklı hata türlerini birleştirmeyi `map_err` (0.1) ya da `From` (0.2) ile zahmetli kılar. Tek bir `any Error` tabanı 0.2'ye kadar yoktur.
- **`From` dönüşümleri ve yetim kuralı.** Dış hata türleri arasında otomatik dönüşüm yazılamaz; köprü hataları için sarmalayıcı gerekir.
- **`?` kapanışlarda sınırlıdır.** `map`/`filter` gibi adaptörlerde hata yaymak için kapanışın `Result` döndürmesi ya da döngü yazmak gerekir.
- **Panik yakalama yoktur.** Bir kitaplık `panic`'i yakalayıp `Result`'a çeviremez; bu, güvenilir sunucu kodunda kütüphane yazarlarına daha fazla disiplin yükler.
- **Release'te `panic = "abort"` varsayılanı `Drop`'ları çalıştırmaz.** Kaynaklar (dosya tutamaçları) süreç sonlanırken işletim sistemi tarafından kapatılır; ama bellek içi tutarlılık garanti edilmez. Bu bilinçli bir hız/boyut tercihidir.
- **Hata türlerinin boyutu `Result`'ın her kullanımını etkiler.** Büyük hata enumları `Result<T, E>`'yi şişirir; tasarım disiplini gerekir.

## Alternatifler

1. **İstisnalar (Java/Python/C++ tarzı).** Gizli kontrol akışı, türsüz yakalama, yığın çözme maliyeti ve `Drop`/`finally` karmaşası getirir; `@noalloc` ve gerçek zamanlı hedeflerle çelişir. Reddedildi.
2. **Go tarzı `error` arayüzü + `if err != nil`.** Açıktır; ama `?` operatörünün kısalığından ve tür güvenli hata birleştirmeden yoksundur. `Result` + `?` seçildi. Reddedildi.
3. **Kontrol edilen istisnalar (Java `throws`).** İmzada görünür; ama sürüm karmaşası, kapsayıcılık ve tür dönüşümü sorunları vardır. `Result` daha basit ve değer tabanlıdır. Reddedildi.
4. **Hata kodları (`errno` tarzı) + dönüş değeri.** Hızlıdır ama tür güvenliği yoktur, unutulması kolaydır ve hata bağlamı taşımaz. Reddedildi.
5. **`Result`'ı `@must_use` olmadan bırakmak.** Kullanılmayan sonuçlar sessizce yutulur. `@must_use` uyarısı seçildi. Reddedildi.
6. **`try { ... }` blokları (Rust `try_blocks` benzeri).** `?`'ı bir kapsam içinde toplar; 0.1 için ek sözdizimi yükü. 1.x'te değerlendirilebilir. Şimdilik reddedildi.
7. **Panikleri varsayılan yakalamak (unwind her profilde).** Güvenilirlik sağlar ama ikili boyutu ve maliyeti artırır; varsayılan abort + debug unwind dengesi seçildi. Reddedildi.

## Geçiş planı

- **0.1:** `Option`, `Result`, `?` (aynı hata türü), `@must_use`, `panic`, debug unwind / release abort, standart hata enumları, `context` yok, `From` yok.
- **0.2:** `Error` arayüzü (`any Error` ile), `From<T>` dönüşümleri ve `?`'ın otomatik dönüşümü, `.context(...)`, `cantle lint` hata kuralları.
- **0.3:** `try` blokları ve `@no_panic` değerlendirmesi; async bağlamında `?` kuralları (RFC 0006).
- **0.5:** `@no_panic`, `requires`/`ensures` sözleşmeleriyle hata ön koşulları.
- **1.0 sonrası:** Hata modelinde kırıcı değişiklik yalnızca edition ile.
