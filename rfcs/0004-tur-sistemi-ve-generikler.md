# RFC 0004: Tür Sistemi ve Generikler

- **Durum:** Kabul edildi (0.1 taslağı) — 27 Aralık 2026
- **Yazar(lar):** Cantle Proje Ekibi
- **Tarih:** 27 Aralık 2026
- **İlgili konular:** RFC 0001 (bellek modeli), RFC 0005 (hata yönetimi), Proje Planı Bölüm 5.5, 7.1–7.2, 9.2

## Özet

Cantle'nin tür sistemi statik, adnominal (arayüzler açıkça uygulanır), tek biçimli (monomorfize) ve **null ile istisna içermeyen** bir sistemdir. İlkel türler sabittir (`Int` = i64, `Float` = f64); hatalar `Option<T>` ve `Result<T, E>` ile değer olarak taşınır; arayüzler statik dağıtımla (generikler) çalışır, dinamik dağıtım (`any Arayüz`) 0.2'de açıkça istenerek kullanılır. Const generics dizi ve tensör boyutlarını türün parçası yapar. Tür çıkarımı yalnızca fonksiyon gövdeleriyle sınırlıdır; imzalar açık yazılır.

## Motivasyon

- **Null ve istisna sınıfı hataları ortadan kaldırmak.** Null referans ve gizli istisna yayılımı, üretimdeki hataların büyük bir kısmıdır. Cantle'de bir değer "yok" olabilir ama bu `Option<T>` ile türde görünür; bir işlem başarısız olabilir ama bu `Result<T, E>` ile dönüş türündedir ve `?` ile açıkça yayılır.
- **Hız için statik dağıtım.** Sanal tablo yoktur; generikler monomorfize edilir. `toplam_alan<T: Alan>(seyler: List<T>)` çağrısı somut tür için tamamen satır içilebilir koda dönüşür.
- **AI için biçim güvenliği.** `Tensor<Float32, [128, 784]>` ile `Tensor<Float32, [784, 10]>`'un çarpımı derleme zamanında denetlenir; yanlış biçimli matris çarpımı çalışma zamanında değil, derlemede patlar (`E0501`).
- **Hızlı ve artımlı derleme.** Yerel çıkarım + açık imzalar, imza değişmedikçe bağımlı fonksiyonların yeniden denetlenmemesini sağlar (Proje Planı Bölüm 7.2, 13.3).

## Kılavuz düzeyinde açıklama

### Türler bir bakışta

| Kategori | Türler |
|---|---|
| Sayılar | `Int` (i64), `Int8/16/32/64`, `UInt8/16/32/64`, `Float` (f64), `Float32` |
| Diğer ilkel | `Bool`, `Char` (Unicode skaler değeri), `()` (birim), `Never` |
| Metin | `String` (UTF-8, değişmez değer), `StringBuilder` (değiştirilebilir tampon) |
| Koleksiyonlar | `List<T>`, `Array<T, N>` (sabit boyut, const generic), `Map<K, V>`, `Set<T>`, `(A, B)` demet |
| Seçenek/Sonuç | `Option<T>`, `Result<T, E>` |
| Sahiplik | `Box<T>`, `Shared<T>`, `Weak<T>`, `Id<T>` (arena tutamacı, 0.2) |
| Sayısal | `Tensor<Dtype, [Boyutlar]>`, `Matrix<Dtype, M, N>` (tensörün kısaltması) |
| Fonksiyon | `(A, B) -> C`, `(A) -> B with async` |
| Soyut | `any Arayüz` (0.2), `impl Arayüz` parametreleri (0.3) |
| Kaçış kapısı | `*T`, `*mut T` (yalnızca `unsafe`), `CStr`, `c_int`... (FFI) |

### `Option`, `Result` ve `?`

```cnt
fn ilk_satir(yol: String) -> Result<String, FsError> {
    let icerik = fs.read_to_string(yol)?      // hata olursa erken döner
    let satir = icerik.lines().next().unwrap_or("")
    Ok(satir.to_string())
}

fn ilk_pozitif(xs: List<Int>) -> Option<Int> {
    for x in xs {
        if x > 0 { return Some(x) }
    }
    None
}
```

`?` hem `Result` hem `Option` üzerinde çalışır: `Result`'ta `Err`'ü, `Option`'ta `None`'u erken döndürür. Ayrıntılı kurallar RFC 0005'tedir.

### Arayüzler ve statik dağıtım

```cnt
interface Alan {
    fn alan(self) -> Float
    fn ad(self) -> String { "şekil" }        // varsayılan metot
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
```

### Const generics: biçim türün parçası

```cnt
let x: Tensor<Float32, [128, 784]> = Tensor.zeros()
let w: Tensor<Float32, [784, 10]>  = Tensor.randn(seed: 0)
let y = x.matmul(w)                 // Tensor<Float32, [128, 10]>
// let z = x.matmul(x)              // HATA[E0501]: [128, 784] × [128, 784] uyumsuz

let dizi: Array<Int, 3> = [1, 2, 3] // sabit boyut, stack'te

fn kare_boyut<const N: Nat>(x: Float) -> Array<Float, N> { /* ... */ }
```

### Dinamik dağıtım (0.2) açıkça istenir

```cnt
fn toplam_alan_dinamik(seyler: List<any Alan>) -> Float {
    var toplam = 0.0
    for s in seyler { toplam += s.alan() }   // sanal çağrı: maliyet görünür
    toplam
}
```

## Ayrıntılı tasarım

### 1. İlkel türler ve sayısal kurallar

- **Boyutlar sabittir:** `Int` her platformda 64 bittir (i64); `Float` her platformda 64 bittir (f64); `Int32`/`Float32` açıkça yazılır. Platforma göre değişen `int`/`long` yoktur.
- **Taşma denetimi:** Debug derlemesinde (`cantle build`, `cantle run`) tam sayı taşması panikler; `--release`'te sarmalanır (ikiye tümleyen). Bu davranış türün parçası değildir, profil ayarıdır; taşma davranışına güvenen kod taşınabilir değildir. Sarmalamayı açıkça isteyen `wrapping_add` gibi metotları kullanır.
- **Örtük sayısal dönüşüm yoktur.** `Int` bir yerde `Float` bekleniyorsa `x.to_float()` ya da `x as Float` yazılır; `Int32` `Int`'e `as Int` ile genişletilir. Sayı sabitleri (literaller) bağlamdan tür alır (`let x: Float = 1` geçerlidir).
- **`as` dönüşümü** sayısal türler arasında açık ve kısaltıcıdır (taşan bitler atılır); denetimli dönüşüm için `Int.try_from(x)` `Option<Int>` döner. `as` referans türleri arasında kullanılmaz (downcast yoktur; `any` için 0.2'de `downcast` API'si gelir).
- **`Char`** bir Unicode skaler değeridir (4 bayt); `String` ile karışmaz (`'a'` karakter, `"a"` metin).
- **`Never`** asla dönmeyen ifadelerin türüdür (`return`, `panic`, `break`); her türle uyumludur. `fn main() -> ()` ile `fn dur() -> Never` arasındaki fark budur.
- **`()` birim türü** tek değerlidir (`()`); işlevsiz dönüşlerde yazılmaz.

### 2. Null ve istisna yoktur

- **Null yoktur.** `null` anahtar sözcüğü yoktur; bir değerin olmayabileceği yerler `Option<T>`'dir. `Option<T>`, `core` içinde tanımlı bir enumdur: `Some(T)` ve `None`. `T` sahiplik kurallarına tabidir: `Option<T>` taşıma, kopya ve desen eşlemeyle kullanılır.
- **İstisna yoktur.** `throw`/`try`/`catch` yoktur; başarısızlık `Result<T, E>` ile değer olarak döner. Gizli kontrol akışı (yığın çözülmesi) yoktur; `Drop` deterministik yıkım için yeterlidir.
- **`panic` bir hata değil, hatadır (bug).** `panic("...")` yalnızca "buraya asla gelinmemeli" durumları içindir; kütüphaneler `panic` yerine `Result` döndürür. Paniklenebilir fonksiyonlar bunu `@no_panic` (0.5) ile işaretleyebilir.
- **Dilin kendi hataları `core` türleridir:** `Option<T>` ve `Result<T, E>` dilin sözdizimiyle (`?`, `if let`) bütünleşir; kullanıcı kendi enumlarıyla aynı desen eşlemesini kullanır.

### 3. Demetler, diziler, dilimler

- **Demet `(A, B, C)`:** alan adı yoktur, erişim `d.0`, `d.1` ile; ayrıştırma `let (x, y) = d`. İki elemanlı demet çift olarak da kullanılır (`(240, 140)`).
- **`Array<T, N>`:** boyutu türde sabit, stack'te ya da satır içinde; `N` const generic'tir. `[1, 2, 3]` sabitinin türü bağlamdan çıkar: `Array<Int, 3>` ya da `List<Int>` (ikisi de mümkünse varsayılan `List<T>`'tir; `@noalloc` bağlamında `Array` önerilir).
- **Dilim (slice) `[]T`:** ödünç görünümdür; `List<T>`'ten `xs.dilim(1..<3)` ile elde edilir; ödünç kurallarına tabidir (RFC 0001 §3), 0.1'de saklanamaz.
- **`StringView`:** `String`'in ödünç görünümü; kopyasız metin işleme.
- **`TensorView<Dtype, [Boyutlar]>`:** 0.4'te tensörlerin kopyasız dilimi (Proje Planı Bölüm 9.2).

### 4. Arayüzler

```cnt
interface Alan {
    fn alan(self) -> Float
    fn ad(self) -> String { "şekil" }
}
```

- **Tanım:** `interface Ad [<generikler>] { [ilişkili türler] metot imzaları [varsayılan gövdeli] }`.
- **Varsayılan metot:** Gövdeli metotlar uygulayan türler tarafından ezilebilir. Varsayılan metot yalnızca arayüzün diğer metotlarını ve `self`'i kullanabilir.
- **Uygulama:** `impl Arayüz for Tür { ... }`. Arayüz adına yakınlık (adnominal) vardır: yapısal uyum (Go'nun implicit interfaces'i) yoktur. Bir türün arayüzü uyguladığı `impl` ile açıkça görünür.
- **Coherence (yetim) kuralı:** Bir `impl`, ya türün ya da arayüzün sahibi olan pakette yazılabilir. Yani başka bir paketin türüne başka bir paketin arayüzünü uygulayamazsın. Uzantı metotları 0.2'de aynı kuralla gelecektir.
- **Kısıtlar:** `fn f<T: Alan + Show>(x: T)`; birden çok kısıt `+` ile. Kısıtlar statik dağıtımı sürer; `T: Alan` olmadan `x.alan()` çağrılamaz.
- **Standart kısıtlar:** `Num`, `Ord`, `Eq`, `Hash`, `Show`, `Default`, `Clone`, `Iterable`, `Send`, `Sync`, `Drop`, `Format` `core`/`alloc` içinde arayüz olarak tanımlıdır (Proje Planı Bölüm 7.2, 15.1).
- **Operatörler arayüzlerle desugar edilir:** `a + b` → `Add::add(a, b)`; `a == b` → `Eq::eq(a, b)`; `for x in xs` → `Iterable` + `Iterator` protokolü (ilişkili `Item` türü 0.3'te; 0.1'de `Iterator` somut `Item` yerine ilişkili tür olmadan, standart kütüphane içinde özel olarak ele alınır).
- **İlişkili türler (0.3):** `interface Iterator { type Item; fn next(inout self) -> Option<Item> }`.
- **Süper arayüzler (0.3'te değerlendirilecek):** `interface Sıralı: Eq { ... }`. 0.1'de kısıtları ayrı ayrı yazmak gerekir (`T: Sıralı + Eq`).
- **`Self` türü:** 0.1'de yalnızca dönüş türünde ve varsayılan metotlarda kullanılır; statik metotlar `impl` bloğunda `fn new(...) -> Self` ile yazılır.
- **Statik metotlar:** `impl Tür { fn new(...) -> Tür }`; arayüz statik metodu gerektirebilir (`fn sifir() -> Self`).
- **Kapsayıcılık yoktur:** Arayüzler kalıtım hiyerarşisi kurmaz; davranış paylaşımı kompozisyonla (bir arayüz uygulayan alan) yapılır.

### 5. Generikler ve monomorfizasyon

- **Sözdizimi:** `fn ad<T, U: Kısıt>(...)`, `struct Kutu<T> { deger: T }`, `enum Sonuc<T, E> { ... }`, `interface Kap<T> { ... }`, `impl<T> Kutu<T> { ... }`.
- **Monomorfizasyon:** Her somut tür bağımsız kod üretir (`List<Int>` ve `List<String>` ayrı). Bu, statik dağıtım ve sıfır maliyetli soyutlama sağlar: sanal tablo yoktur, metot çağrıları satır içilebilir.
- **Kod paylaştırma:** Aynı makine koduna derlenen somutlaşmalar (ör. işaretçi boyutlu türler için) derleyici tarafından birleştirilir; ikili boyut şişmesi azaltılır.
- **`@noalloc` ve generikler:** Generik `@noalloc` bir fonksiyonun **tüm** somutlaşmaları tahsissiz olmalıdır; bir somutlaşma tahsis ediyorsa derleme hatasıdır (Proje Planı Bölüm 6.6). Bu, `@noalloc`'un çağıran tarafından görülebilir olmasını sağlar.
- **Generik kodda `Drop`:** `T` herhangi bir tür olabilir; `T`'nin `Drop` uygulayıp uygulamaması generic kodu değiştirmez (Rust'taki `Drop` specialization sorunu yaşanmaz, çünkü monomorfizasyon her somutlaşmayı ayrı derler).
- **Özyinelemeli generik türler** sonsuz boyut oluşturuyorsa `E0506` hatası verir ve `Box<T>` önerilir (ör. `enum Liste { Dugum(Int, Liste) }` yerine `Box<Liste>`).
- **Hindley-Milner yoktur.** Tam çıkarım yerine iki yönlü (bidirectional) yerel denetim kullanılır: beklenen tür aşağı, ifade türü yukarı akar. Bu, hata mesajlarını anlaşılır ve derlemeyi hızlı tutar.
- **Özelleştirme (specialization) 0.1'de yoktur;** aynı generik fonksiyonun belirli bir tür için ayrı uygulaması 1.x'te değerlendirilebilir.
- **Daha yüksek mertebeden türler (HKT) yoktur;** `Functor`/`Monad` benzeri soyutlamalar 0.1'in konusu değildir.

### 6. Const generics

- **Tanım:** `const N: Nat` biçiminde tür parametresi; `Nat` negatif olmayan tam sayıdır. `const M: Nat, const K: Nat, const N: Nat` (Proje Planı Bölüm 9.5 GPU örneği).
- **Kullanım:** `Array<T, N>`, `Tensor<Float32, [M, K]>`, `Matrix<Float32, 4, 4>`.
- **Değerlendirme:** Const argümanlar `cantle-const-eval` tarafından derleme zamanında değerlendirilir; toplama/çarpma gibi sabit ifadeler (`Array<T, {N * 2}>`) desteklenir (süslü parantez const argüman ifadesini sınırlar; 0.1'de basit aritmetik yeterlidir).
- **Biçim denetimi:** `matmul` benzeri işlemler `[M, K] × [K, N] -> [M, N]` kuralıyla denetlenir; uyumsuzluk `E0501`'dir ve iki boyutun nerede çakıştığını gösterir.
- **Sınırlar:** Const generic'ler 0.1'de yalnızca tam sayı ve bool değerleri alır; dizi/tür düzeyinde genel const değerlendirme 0.3'te genişletilir. `const fn` (0.1'de sınırlı) sabit ifadeleri hesaplamak için kullanılabilir.
- **Sembolik boyutlar:** `B: Nat` bir fonksiyon generiği olarak tensörlerde kullanılır (`Tensor<Float32, [B, 784]>`); dinamik boyut `?` çalışma zamanı denetimi gerektirir.

### 7. Dinamik dağıtım: `any Arayüz` (0.2)

- `any Alan` tür silinmiş bir referanstır: veri işaretçisi + sanal tablo (vtable). Somut tür `Daire`, `any Alan`'a dönüştürüldüğünde vtable bağlanır.
- **Nesne güvenliği kuralları:** `any Arayüz` yalnızca şu arayüzler için kullanılabilir: generik metodu olmayan, `Self`'i dönüş türü olarak kullanmayan, ilişkili türü olmayan (0.2'de). Aksi hâlde `E0508`.
- **Maliyet görünürdür:** `any` bir sanal çağrıdır; sıcak döngüde kullanılmaz. `@noalloc` açısından sorun değildir (tahsis yoktur) ama `cantle lint` sanal çağrıyı `L0204` ile not eder.
- **Sahiplik:** `any Arayüz` ödünçtür (varsayılan `let`); sahipli dinamik tür için `Box<any Arayüz>` ya da `Shared<any Arayüz>` kullanılır. `any` 0.2'de gelir; 0.1'de yalnızca statik dağıtım vardır.

### 8. `impl Arayüz` parametreleri (0.3)

`fn yazdir(x: impl Show)` sözdizimi, `fn yazdir<T: Show>(x: T)` için kısayoldur. 0.3'te gelecektir; 0.1'de generik parametre açıkça yazılır.

### 9. `Send` ve `Sync`

- **`Send`:** Değerin sahipliği başka bir iş parçacığına aktarılabilir. Değer türleri (`Int`, `String`, `List<T>` eğer `T: Send`), `Box<T>` (`T: Send`), `Shared<T>` (`T: Send + Sync`) `Send`'tir. Ham işaretçiler `Send` değildir.
- **`Sync`:** Değere birden çok iş parçacığından `let` ödünç verilebilir. `Shared<T>` (`T: Sync`) `Sync`'tir; `Mutex<T>` (`T: Send`) `Sync`'tir. CoW koleksiyonları tek iş parçacıklıdır; `Sync` değildir.
- **Otomatik çıkarım:** `Send`/`Sync` üye türlerden otomatik türetilir; `unsafe impl Send for Tür` yalnızca `unsafe` gerekçesiyle yazılabilir.
- 0.3'teki eşzamanlılık modeli bu kısıtlara dayanır (RFC 0006).

### 10. Tür çıkarımının sınırları

| Konu | Kural |
|---|---|
| Değişken türleri | Gövde içinde çıkarılır (`let x = 1 + 2` → `Int`) |
| Fonksiyon imzaları | **Açık yazılır**; dönüş türü ve parametre türleri çıkarılmaz |
| Generik çağrılar | Tür argümanları bağlamdan çıkarılır; çıkarılamazsa açıkça yazılır (`Vec::<Int>::new()` yerine `List.new()` + tür açıklaması) |
| Boş koleksiyonlar | `let l = []` hata verir (`E0505`); bağlam ya da açıklama gerekir (`let l: List<Int> = []`) |
| Kapanış parametreleri | Bağlamdan çıkarılır (ör. `map(|x| ...)`); bağlam yoksa açık yazılır |
| Sayı sabitleri | Varsayılan `Int` / `Float`; bağlam türü belirler |
| Dönüş türü çıkarımı | Yok (`fn f() { 1 }` → `()` beklenir; `1` uyumsuzdur) |
| İleri referans | Yok; fonksiyonlar sıradan bağımsızdır, türler sıraya bağlı değildir |
| Yerel çıkarım kapsamı | Fonksiyon gövdesi; bloklar arası tür bilgisi taşınır ama modül/fonksiyon sınırını geçmez |

Yerel çıkarımın nedeni üçlüdür: (1) artımlı derleme — imza değişmedikçe bağımlılar yeniden denetlenmez; (2) okunabilirlik — API sözleşmesi imzadadır; (3) hata mesajı — "beklenen X, bulunan Y" net olur.

### 11. Tanı kodları (bu RFC'den doğanlar)

| Kod | Anlam | Örnek |
|---|---|---|
| `E0500` | Tür uyumsuzluğu | "beklenen `Float`, bulunan `Int`; `x.to_float()` düşünün" |
| `E0501` | Tensör/biçim uyumsuzluğu | "`[128, 784] × [128, 784]` uyumsuz: iç boyutlar 784 ≠ 128" |
| `E0502` | Eksik arayüz kısıtı | "`T: Alan` gerekli; `T` için `Alan` uygulanmamış" |
| `E0503` | Yetim (coherence) ihlali | "`impl Alan for Daire` bu pakette yazılamaz: ne tür ne arayüz burada tanımlı" |
| `E0504` | Arayüz metodu eksik | "`impl Alan for Daire`: `alan` uygulanmamış" |
| `E0505` | Tür çıkarılamıyor | "`[]` için öğe türü çıkarılamıyor; `List<Int>` yazın" |
| `E0506` | Sonsuz boyutlu özyinelemeli tür | "`Liste` kendini doğrudan içeriyor; `Box<Liste>` kullanın" |
| `E0507` | Sayı sabiti aralık dışı | "`300` `u8` için aralık dışında (0–255)" |
| `E0508` | Nesne güvenli olmayan arayüz | "`Iterator` `any` olarak kullanılamaz: ilişkili türü var" |
| `W0501` | Kullanılmayan tür parametresi | "`T` hiçbir yerde kullanılmıyor" |

## Dezavantajlar

- **Monomorfizasyon ikili boyutu ve derleme süresini büyütür.** `List<T>`'nin her farklı `T` için ayrı kod üretmesi, büyük projelerde ikiliyi şişirebilir ve derleme süresini artırabilir. Paylaştırma ve `any` ile sınırlandırma azaltır; ama sıfır maliyetli soyutlamanın bedeli budur.
- **Yerel çıkarım, daha az yazılan ama daha çok açıklama gerektiren kod demektir.** `let l = []` gibi durumlarda tür yazmak zorunludur; zincirleme kapanışlarda bazen parametre türü yazmak gerekir.
- **Adnominal arayüzler esneklik kaybıdır.** Go'nun yapısal arayüzlerine alışkın kullanıcı, bir türü bir arayüze uydurmak için `impl` yazmak zorundadır; ayrıca yetim kuralı, dış türlere dış arayüz uygulamayı engeller.
- **`any` 0.1'de yoktur.** Dinamik heterojen koleksiyonlar (`List<any Alan>`) 0.2'ye kadar enum + `match` ile veya generiklerle yazılır.
- **İlişkili türler 0.3'te gelir.** İteratör protokolü 0.1'de standart kütüphane içinde özel ele alınır; kullanıcı tanımlı iterator'lar 0.3'e kadar sınırlıdır.
- **Sayısal dönüşümler açıktır.** `Int` ve `Float` arasında her dönüşümde `to_float()`/`as` yazmak gürültü ekler; C/Java'nın örtük genişletmelerine alışkın kullanıcı zorlanır.
- **Const generics'in 0.1 sınırı** (yalnızca tam sayı/bool) bazı genel amaçlı derleme zamanı hesaplarını 0.3'e bırakır.

## Alternatifler

1. **Go tarzı yapısal arayüzler (örtük uyum).** Esnektir; ama niyeti gizler ve iki paketin rastlantısal uyumu kırılgan olur. Adnominal + yetim kuralı seçildi. Reddedildi.
2. **Tip silme (Java tarzı generikler).** İkili boyutu küçültür ama kutulama, çalışma zamanı tür denetimi ve hız kaybı getirir; `@noalloc` ve tensör biçim güvenliğiyle uyumsuzdur. Reddedildi.
3. **Tam şablon (C++ tarzı) — kısıtsız, `SFINAE`/kavramlarla.** Aşırı güçlü ama hata mesajları kötü, derleme süreleri uzun. Kısıtlı generikler (arayüz kısıtları) tercih edildi. Reddedildi.
4. **Tam çıkarım (Hindley-Milner, OCaml/Haskell tarzı).** Daha az yazım; ama okunabilirlik, artımlılık ve hata mesajı kalitesi düşer. Yerel çıkarım seçildi. Reddedildi.
5. **Null birleşim türleri (`T | null`) ve istisnalar.** Null güvenliği kısmen sağlanır ama `Option<T>`'ın sağladığı desen bütünlüğü ve `?` kolaylığı kaybolur; istisnalar gizli kontrol akışı getirir. Reddedildi.
6. **Örtük sayısal dönüşümler (C/Java tarzı).** Kısa yazım; ama taşma ve hassasiyet kaybı hatalarını gizler. Açık dönüşüm seçildi. Reddedildi.
7. **Kademeli türleme (TypeScript tarzı `any`).** Prototipleme kolaylığı; ama güvenliği ve performansı belirsizleştirir. Reddedildi; `any Arayüz` yalnızca açık tür silme içindir.

## Geçiş planı

- **0.1:** İlkel türler, `String`/`StringBuilder`, `List`/`Array<T,N>`/`Map`/`Set`/demet, `Option`/`Result`, arayüzler + statik dağıtım, monomorfize generikler, temel const generics (`Array<T, N>`), tür çıkarımı sınırları, `?`, `@must_use`. `any`, `impl Arayüz`, ilişkili türler yoktur.
- **0.2:** `any Arayüz` (nesne güvenliği kurallarıyla), uzantı metotları, `From` benzeri dönüşümler.
- **0.3:** İlişkili türler, `impl Arayüz` parametreleri, süper arayüzler, genişletilmiş const değerlendirme.
- **0.4:** `Tensor`, `Matrix`, `TensorView` biçim türleri ve `grad` efektli türler.
- **1.0 sonrası:** Özelleştirme, gelişmiş const generics yalnızca edition ile ya da yeni sürümle değerlendirilir.
