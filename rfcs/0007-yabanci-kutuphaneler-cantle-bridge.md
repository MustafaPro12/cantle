# RFC 0007: Yabancı Kütüphaneler — Cantle Bridge

- **Durum:** Taslak
- **Yazar(lar):** Cantle Proje Ekibi
- **Tarih:** 27 Aralık 2026
- **İlgili konular:** RFC 0001 (bellek modeli), RFC 0005 (hata yönetimi), RFC 0006 (efektler), Proje Planı Bölüm 16

## Özet

Cantle, diğer dillerin kütüphanelerini "tek ekosistem" gibi kullanmayı hedefler: geliştirici tek paket yöneticisi (`cantle add`), tek manifest (`Cantle.toml`), tek kilit dosyası (`Cantle.lock`) ve tek dokümantasyon görünümü kullanır; paketin altında C, C++, Python, JavaScript/TypeScript, Rust, JVM, .NET veya WASM kodu olabilir. Her yabancı paket, **Cantle Bridge** adı verilen köprü katmanıyla tipli, güvenli bir Cantle API'sine dönüşür.

Bu RFC köprünün ne olduğunu, birleşik paket modelini, dil başına köprü katmanlarını ve sürüm sırasını (C 0.1; C++ ve tarayıcı JS 0.2; Python ve WASM Component 0.4; Rust ve Node 0.5; JVM ve .NET 0.6), güvenlik sınırlarını ve hız maliyetlerini tanımlar. Temel dürüstlük: **bu sihir değildir.** Yabancı kod "sihirle" Cantle olmaz; etrafına tipli, güvenli, test edilmiş bir sarmalayıcı yazılır ve her köprünün maliyeti, güvenlik sınırı ve sınırlaması vardır.

## Motivasyon

Bir dilin ekosistemi, o dilin kütüphanelerinden fazlasıdır. Yapay zeka Python'da (PyTorch, NumPy), sistem ve ağ C/C++'ta (SQLite, OpenSSL, libcurl), web JavaScript'te, kurumsal dünya JVM ve .NET'tedir. Yeni bir dilin bu ekosistemleri yeniden yazması on yıllar alır — Mojo'nun Python uyumluluğa yatırım yapması, Carbon'ın C++'ı çağırmaya çalışması tesadüf değildir.

Cantle'nin tezi burada nettir: **"Python'u değiştirme, köprü kur."** Ama bu, "her kütüphaneyi bedava kullanma" vaadi değildir. Yabancı kütüphanelerin üç bedeli vardır: (1) **güvenlik** — yabancı kod güvenli değildir, hatalı bir işaretçi tüm süreci çökertebilir; (2) **hız** — sınır geçişi, kopya, GIL, ABI dönüşümü; (3) **bilişsel/araçsal yük** — iki derleyici, iki hata ayıklayıcı, iki paket yöneticisi. Cantle Bridge bu bedelleri gizlemek yerine görünür kılmayı ve mümkün olduğunca azaltmayı hedefler.

## Kılavuz düzeyinde açıklama

### Tek komut, tek manifest, çok kaynak

```sh
cantle add sqlite --from c
cantle add numpy --from pypi
cantle add lodash --from npm
cantle add torch --from pypi --bridge dlpack
```

```toml
[dependencies]
cantle-ml = "0.4"                                         # saf Cantle
sqlite    = { source = "c", version = "3.45", headers = "vendor/sqlite3.h" }
numpy     = { source = "pypi", version = "2.1", bridge = "auto" }
torch     = { source = "pypi", version = "2.9", bridge = "dlpack" }   # sıfır kopya tensör
lodash    = { source = "npm", version = "4.17", bridge = "napi" }
serde_json = { source = "crates.io", version = "1.0", bridge = "cbindgen" }
kafka     = { source = "jvm", version = "3.7", bridge = "jni" }
newtonsoft = { source = "nuget", version = "13.0", bridge = "nativeaot" }
bzip2     = { source = "wasm", version = "1.0", bridge = "wit" }        # kum havuzlu
```

### C köprüsü (0.1): ekosistemin temeli

```cnt
// cantle bind c --header sqlite3.h --library sqlite3
// üretilen bildirimler (basitleştirilmiş)
extern "c" {
    fn sqlite3_open(filename: CStr, db: *mut *mut sqlite3) -> c_int
    fn sqlite3_close(db: *mut sqlite3) -> c_int
    fn sqlite3_exec(db: *mut sqlite3, sql: CStr, cb: c_void, arg: c_void, err: *mut CStr) -> c_int
}

// güvenli sarmalayıcı (iskelet üreticiden, gövde elle)
pub struct Veritabani { ham: *mut sqlite3 }

impl Veritabani {
    pub fn ac(yol: String) -> Result<Veritabani, SqliteHata> {
        var ham: *mut sqlite3 = null
        let kod = unsafe { sqlite3_open(yol.to_cstr(), &mut ham) }
        if kod != 0 { return Err(SqliteHata(kod)) }
        Ok(Veritabani { ham })
    }
}

impl Drop for Veritabani {
    fn drop(inout self) { unsafe { sqlite3_close(self.ham) } }
}
```

### Python köprüsü (0.4): AI için kritik halka

```cnt
use py.*

fn numpy_ortalamasi(x: List<Float>) -> Result<Float, PyError> with py {
    let np = py.import("numpy")?
    let dizi = np.call("array", [x])?
    let ortalama = dizi.attr("mean")?.call([])?
    ortalama.as_f64()
}

fn torch_egit(torch: Py<Module>, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Result<(), PyError> with py {
    // DLPack: Cantle tensörü PyTorch'a kopyasız geçer
    let tx = torch.call("tensor", [x.to_dlpack()])?
    let ty = torch.call("tensor", [y.to_dlpack()])?
    let kayip = torch.call("cross_entropy", [tx, ty])?
    kayip.attr("backward")?.call([])?
    Ok(())
}
```

### Python'dan Cantle çağırma (ters yön)

```cnt
@export(py)
fn hizli_toplam(x: TensorView<Float32, [N]>) -> Float32 {
    var s = 0.0
    for i in 0..<N { s += x[i] }
    s
}
```

`cantle build --python` bir Python eklentisi (`.so`/`.pyd`) ve `pyproject.toml` üretir; `pip install` edilebilir tekerlek `cantle py build` ile oluşturulur. Böylece Cantle ile yazılmış hızlı bir çekirdek Python ekosisteminin içine doğrudan girer.

## Ayrıntılı tasarım

### 1. İlkeler

1. **Tek kapı, çok kaynak.** `cantle add numpy --from pypi`, `cantle add sqlite --from c`, `cantle add lodash --from npm` hepsi aynı komuttur; farkı `--from` ve köprü türüdür.
2. **Köprü = sarmalayıcı + sözleşme.** Yabancı kod sihirle Cantle olmaz; etrafına tipli, güvenli, test edilmiş bir sarmalayıcı yazılır (elle ya da üretici ile).
3. **Sınır görünür ve `unsafe`'tir.** Her yabancı çağrı altta `unsafe`'tir; köprü doğrulamayı (null denetimi, uzunluk, hata kodu, sahiplik) yapıp güvenli API sunar. Güven sınırı (trust boundary) her köprü için belgelenir.
4. **Maliyet gizlenmez.** Kopya, GIL, ABI dönüşümü, çalışma zamanı başlatma: hepsi belgelenir ve mümkün olduğunca türde/araçta görünür (`with py`, `extern "js"`, `TensorView`, `DLPack`).
5. **Kum havuzu tercih edilir.** WASM bileşenleri (Component Model) mümkün olan her yerde en güvenli köprüdür; yerel köprüler (C, Python) daha hızlıdır ama daha az güvenlidir.
6. **Tek paket modeli.** Kayıt defterindeki her paket bir `kind` taşır: `cantle`, `c`, `cpp`, `py`, `js`, `rust`, `jvm`, `dotnet`, `wasm`. `cantle add` bu türe göre doğru köprüyü ve derleme adımlarını seçer; sonuç `Cantle.lock`'a yazılır (tam sürüm, kaynak URL'si, sha256, köprü türü, platform).

### 2. Köprü katmanları

| Kaynak | Mekanizma | Otomasyon | Zorluk | Sürüm |
|---|---|---|---|---|
| **C** | C ABI; `cantle bind c --header x.h` → `extern "c"` bildirimleri + güvenli sarmalayıcı iskeleti | Yüksek (başlık → imza) | Düşük | **0.1** |
| **C++** | C ABI + ince `extern "C"` shim (elle veya yarı otomatik); sistem C++ derleyicisiyle derleme | Orta (şablonlar/ABI yok) | Orta | **0.2** |
| **JS (tarayıcı)** | `extern "js"` + wasm-bindgen tarzı yapıştırıcı; `web.dom` önceden üretilmiş köprü | Yüksek | Düşük–Orta | **0.2** |
| **WASM** | WASI + Component Model (WIT) — herhangi bir dilin wasm bileşeni; wasmtime C API ile gömme | Yüksek (WIT tipli) | Orta | **0.4** |
| **Python** | Gömülü CPython (`libpython`) + PyO3 tarzı API; buffer protocol / DLPack ile sıfır kopya; GIL yönetimi; ters yönde Python eklentisi üretme | Orta | Orta | **0.4** |
| **Rust** | Kararlı ABI yok → `extern "C"` + `cbindgen`; `cargo build --release` ile `staticlib` | Orta | Orta | **0.5** |
| **JS (Node.js)** | N-API (kararlı ABI) ile `.node` eklentisi | Orta | Orta | **0.5** |
| **JVM** | JNI Invocation API ile JVM gömme veya GraalVM native-image paylaşımlı kütüphane; yansıma ile sarmalayıcı üretimi | Düşük–Orta | Yüksek | **0.6** |
| **.NET** | NativeAOT ile `UnmanagedCallersOnly` dışa aktarımlar veya `hostfxr` ile CoreCLR barındırma | Düşük–Orta | Yüksek | **0.6** |
| **Diğer** (Lua, Ruby, PHP...) | Lua: gömülü (küçük); Ruby: C API; PHP: C ABI | Değişir | Değişir | **0.6+ (topluluk)** |

### 3. C köprüsü (0.1)

C ABI, dünyanın tek evrensel kararlı ikili arayüzüdür; neredeyse her dil C ABI'ye çıkabilir. Cantle'nin ilk köprüsü budur.

- **Üretilen:** `extern "c"` imzaları, `@repr(c)` struct'lar, sabitler, enum değerleri.
- **Elle yazılan:** sahiplik kararları, hata eşlemesi, `Drop`, doğrulama (null, uzunluk, kod).
- **Sınırlar:** C makroları çağrılamaz (sabitler ayrıştırılır); değişken argümanlı (`printf` tarzı) fonksiyonlar sınırlı; `setjmp/longjmp` Cantle yığın çerçeveleri üzerinden yasaktır; bit alanları (bitfields) sarmalayıcı gerektirir.
- **Derleme:** Sistem C derleyicisi (MSVC, clang, gcc) veya satıcılı kaynaklar (`cc` benzeri sürücü) kullanılır; Windows'ta MSVC Build Tools gerekir (kurulum sihirbazı denetler).
- **Sahiplik:** C işaretçileri `unsafe`; sarmalayıcı kimin serbest bırakacağını (`Drop`, `close()`) belirler ve belgeler.
- **Güvenlik sınırı:** Sarmalayıcının doğruladığı her şey güvenli API'nin sözleşmesidir; doğrulanmayan C davranışı `unsafe` bloğunda kalır. `cantle audit` C kütüphanelerinin bilinen CVE'lerini OSV'den denetler.

### 4. C++ köprüsü (0.2)

C++'ın kararlı bir ABI'si yoktur (isim düzenleme, şablonlar, istisnalar, stdlib ABI'si). Yaklaşım:

- **İnce `extern "C"` shim:** Her C++ kütüphanesi için küçük bir C sarmalayıcı yazılır (`extern "C"` fonksiyonlar + opak tutamaçlar), sistem C++ derleyicisiyle derlenir, Cantle C ABI üzerinden çağırır. Şablonlar shim içinde somutlaştırılır.
- **Yarı otomatik (0.4):** `libclang` tabanlı `cantle bind cpp`, basit sınıflar için shim iskeleti üretir; şablon metaprogramlama ve istisnalar elle ele alınır.
- **Dürüst:** "C++ kütüphanelerinin çoğu C ABI'si sunmaz; sarmalayıcı yazmak gerekir." Bu, Carbon'ın on yıllık hedefinin küçük bir kısmıdır; Cantle C++'ı **çağırır**, C++'ın yerine geçmez. `Drop` ↔ RAII, `Result` ↔ C++ istisnaları (shim'de `try/catch` ile yakalanır).

### 5. Python köprüsü (0.4)

İki yön vardır: **Cantle'dan Python çağırma (gömülü CPython)** ve **Python'dan Cantle çağırma (eklenti üretme)**.

- **GIL (Global Interpreter Lock):** Python çağrıları GIL'i alır; `cantle-py` GIL'i güvenli bir tutamaçla yönetir (`with gil { ... }`), uzun süren yerel hesaplamalarda GIL serbest bırakılır. Python 3.13+ serbest iş parçacıklı (free-threaded) yapılar 0.5'te desteklenir.
- **Sıfır kopya:** NumPy dizileri **buffer protocol**, PyTorch/JAX tensörleri **DLPack** ile kopyasız paylaşılır; `TensorView` ve `DLPack` türleri `cantle-ml` içinde birinci sınıftır.
- **Hata eşlemesi:** Python istisnaları `PyError`'a (tür, mesaj, geri izleme) çevrilir; `?` ile yayılır.
- **Referans sayımı:** `Py<T>` sarmalayıcısı CPython referans sayımını RAII ile yönetir; sızıntılar testlerde denetlenir.
- **Efekt:** Python çağrıları `with py` efekti taşır (RFC 0006); bu, imzada görünür bir maliyet ve kısıttır.
- **Dürüst bedeller:** GIL iş parçacığı ölçeklenmesini sınırlar; çağrı başına ~0,1–1 µs ek yük; dönüşüm maliyeti (buffer/DLPack kullanılmazsa); CPython çalışma zamanının kurulu olması veya gömülmesi (10–30 MB) dağıtımı zorlaştırır; iki çalışma zamanının hata ayıklaması; Python paketlerinin kendi çözümleyicisi (`pip`) devreye girer — Cantle iki paket yöneticisini birleştirmez, Python paketlerini olduğu gibi kullanır ve sürümü kilitler.
- **`pickle` yasak:** Python köprüsü `pickle` ile model yüklemeyi önermez; `safetensors` tercih edilir (Proje Planı Bölüm 17.3).

### 6. JavaScript/TypeScript köprüsü

- **Tarayıcı (0.2):** `extern "js"` bildirimleri; `cantle bind js` wasm-bindgen tarzı yapıştırıcı üretir: dizeler ve diziler doğrusal bellekte (linear memory) geçer, `Promise` ↔ Cantle `async`, `JsValue` opak tutamaçtır. `web.dom`, `web.fetch`, `web.canvas` köprüleri WebIDL'den üretilmiştir.
- **Node.js (0.5):** N-API (kararlı ABI) ile `.node` eklentisi; `cantle build --node`; async işler `napi_async_work` ve threadsafe function ile.
- **QuickJS (0.5):** Node gerektirmeyen küçük betik eklentileri için gömme alternatifi.
- **Dürüst bedeller:** JavaScript'in GC'si vardır; JS nesneleri bizim bellek modelimizde değildir → `JsValue` tutamaçları elle/sonlandırıcı ile bırakılır. Çağrı başına ~50–200 ns; olay döngüsü tek iş parçacıklıdır (engelleyen çağrı yasak). TypeScript tipleri çalışma zamanında yoktur; `cantle bind js` `.d.ts` dosyasından Cantle imzaları üretir, ama tipler "en iyi çaba"dır. Tarayıcıda DOM'a her erişim sınır geçişidir; sıcak döngüde DOM'a tek tek yazmak yerine toplu güncelleme gerekir.

### 7. WASM Component Model (0.4): "her dil için tek köprü"

Herhangi bir dil WASM bileşenine derlenebiliyorsa (Rust, C/C++, Go/TinyGo, Python `componentize-py`, JS `jco`, C#, Kotlin...), dışa aktardığı **WIT** arayüzleri tiplidir ve Cantle bunları `cantle add wasm:...` ile içe aktarır. Bileşen, wasmtime C API'si ile süreç içinde (veya tarayıcıda) **kum havuzunda** çalışır.

- **Avantajlar:** Yetenek tabanlı kum havuzu (dosya/ağ erişimi açıkça verilir), tipli arayüz, ABI kayması yok, dil bağımsız, tek köprüyle onlarca dil.
- **Bedeller:** Sınırda kopyalama; çalışma zamanı ek yükü; her kütüphane WASM'a derlenemez (iş parçacıkları, GIL, sistem çağrıları, GPU); WASI preview 2 olgunlaşıyor.
- **Stratejik değer:** "Bütün dillerin kütüphaneleri tek kütüphane gibi" hedefine en yakın yol budur; ama yalnızca WASM'a derlenen alt kümeyi kapsar. Yerel köprüler (C, Python) hız ve kapsam için gerekli olmaya devam eder.

### 8. Rust, JVM, .NET

- **Rust (0.5):** Kararlı ABI yoktur; `#[no_mangle] pub extern "C"` + `cbindgen` başlıkları; `cantle bind rust --crate yol` `cargo build --release` ile `staticlib` üretir ve bağları yazar. Generikler, trait'ler, `Result`/`Option` sınırı geçmez (C'ye indirgenir); panikler sınırda `catch_unwind` ile yakalanır. Rust'ın kendi tür sistemi Cantle'ye taşınmaz.
- **JVM (0.6):** JNI Invocation API ile `libjvm` yüklenir, JVM oluşturulur, sınıflar yüklenir, metotlar çağrılır; ya da GraalVM `native-image` ile paylaşımlı kütüphane üretilip C giriş noktaları çağrılır (daha iyi başlangıç). Sarmalayıcı üretimi sınıf taraması/yansıma ile yarı otomatik. **Dürüst:** JVM kütüphanesi kullanmak, JVM'i içine gömmek demektir: ~100 ms+ başlangıç, onlarca MB bellek, çöp toplayıcı (JVM'in kendi GC'si) geri gelir. Bu yüzden JVM köprüsü "son çare" olarak konumlanır.
- **.NET (0.6):** Tercih: C# kütüphanesini **NativeAOT** ile derleyip `UnmanagedCallersOnly` giriş noktalarıyla yerel paylaşımlı kütüphane üretmek (GC yok, hızlı başlangıç). Alternatif: `hostfxr`/`nethost` ile CoreCLR barındırma (ağır; GC ve çalışma zamanı gelir). Sarmalayıcı üretimi derleme meta verisinden (0.6).

### 9. Güvenlik sınırı ve tehdit modeli

| Sorun | Neden zor | Cantle'nin yaklaşımı |
|---|---|---|
| **ABI** | C dışında kararlı ABI yok; C++/Rust/JVM/.NET kendi kurallarını taşır | C ABI tek evrensel sınır; diğerleri adaptör (shim, cbindgen, JNI, NativeAOT, WIT) |
| **Güvenlik** | Yabancı kod güvenli değil; hatalı işaretçi tüm süreci çökertebilir | Köprü = `unsafe` sınır + doğrulama + `Drop`; WASM kum havuzu; `cantle audit`; Miri ve sanitizer'lar |
| **Performans** | Sınır geçişi ve kopya maliyeti; GIL; olay döngüsü | Sıfır kopya (buffer, DLPack, `StringView`, mmap), toplu çağrılar, sınır geçişini türde göstermek (`with py`, `extern "js"`) |
| **İş parçacıkları** | GIL, JVM iş parçacıkları, Node olay döngüsü, .NET sync context | Her köprü kendi eşzamanlılık modelini belgeler; `async` sınırında engelleme yasak; GIL tutamacı |
| **Hata modelleri** | İstisnalar ↔ `Result` ↔ hata kodları ↔ `errno` | Köprü başına eşleme tablosu; `?` ile yayılma; geri izleme korunur |
| **Bellek sahipliği** | Kim ayırır, kim serbest bırakır? | `Drop` sarmalayıcıları; sahiplik belgelenir; sızıntı testleri |
| **Dağıtım** | Yabancı çalışma zamanları (Python, JVM, .NET) ikiliyi büyütür | "Yerel bağımlılık" ve "gömülü çalışma zamanı" seçenekleri; WASM tercih edilir |
| **Araçlar** | İki derleyici, iki hata ayıklayıcı, iki paket yöneticisi | `cantle bind` üreticileri, `cantle bridge test` uyum testleri, köprü başına CI matrisi |
| **Lisans** | Yabancı lisanslar (GPL vb.) bulaşabilir | Kayıt defteri lisans gösterir; `cantle audit --licenses`; uyumluluk uyarıları |

**Güven sınırı belgesi:** Her köprü paketi `BRIDGE.md` (ya da manifest alanı) ile şunları bildirir: hangi işlemlerin `unsafe` olduğu, hangi girdilerin doğrulandığı, kimin ayırıp kimin serbest bıraktığı, iş parçacığı modeli, hata eşlemesi ve bilinen sınırlar. `cantle audit` bu belgenin varlığını denetler.

**Kum havuzu:** WASM bileşenleri yetenek tabanlı kum havuzundadır; C/C++/Python gibi yerel köprüler süreç içinde çalışır ve tam güven sınırı oluşturmaz. Yerel köprü kullanan bir uygulama, o kütüphanenin güvenlik açıklarını devralır; bu yüzden `cantle audit`, SBOM ve imza (RFC dışı, Proje Planı Bölüm 17) birlikte çalışır.

### 10. Hız maliyetleri (dürüst tablo)

| Köprü | Tipik sınır geçişi | Ek maliyet | Azaltma |
|---|---|---|---|
| C | Doğrudan C ABI çağrısı | ~1–5 ns (çağrı + `unsafe` sarmalayıcı) | Sıcak döngüde sarmalayıcıyı satır içi; toplu çağrı |
| C++ (shim) | C ABI + shim | ~1–10 ns + shim'in kopyası | Opak tutamaç, `StringView`, toplu işlem |
| Python | Gömülü CPython + GIL | ~0,1–1 µs/çağrı; DLPack/buffer ile kopyasız | Sıcak döngüyü Cantle'da yaz; tensörleri DLPack ile geçir |
| JS (tarayıcı) | wasm ↔ JS glue | ~50–200 ns/çağrı + doğrusal bellek kopyası | Toplu güncelleme; `web.dom` toplu API |
| Node (N-API) | `.node` eklentisi | ~50–200 ns + async iş kuyruğu | `napi_async_work`; sıcak yolu Cantle'da tut |
| WASM Component | wasmtime + WIT | Kopyalama + çalışma zamanı; ~µs seviyesi | Toplu arayüzler; kum havuzu gerekmiyorsa yerel köprü |
| Rust (staticlib) | C ABI | ~1–5 ns | `extern "C"` sarmalayıcı; generikleri sınırda somutlaştır |
| JVM | JNI / GraalVM | ~100 ms+ başlangıç; onlarca MB; GC | GraalVM native-image; uzun ömürlü süreç |
| .NET | NativeAOT | Küçük başlangıç; GC yok (NativeAOT) | NativeAOT tercih; `hostfxr` son çare |

### 11. Neden "sihir değil"?

- **Semantik farklar sınırda kaybolur.** Python'un dinamik tipleri, JS'in `undefined`'ı, C++ istisnaları, JVM'in GC'si ve Rust'ın `Result`'ı Cantle'nin tür sistemine "kendiliğinden" taşınmaz; her biri köprüde açık bir eşleme tablosu ister.
- **Otomasyon sınırlıdır.** `cantle bind c` imzaları üretir ama sahiplik kararlarını veremez; `cantle bind cpp` şablonları çözemez; JVM/.NET sarmalayıcıları "en iyi çaba"dır.
- **Çalışma zamanı vergisi geri gelebilir.** JVM/.NET/CoreCLR köprüsü GC'yi, Python köprüsü GIL'i, JS köprüsü olay döngüsünü getirir. Cantle'nin "GC yok" iddiası, gömülen yabancı çalışma zamanı için geçerli değildir; bu, köprünün belgelenmiş bedelidir.
- **İki dünya, iki hata ayıklayıcı.** Yabancı kodun hatası iki dünyanın sınırında ortaya çıkar; `cantle bridge test` ve köprü başına CI matrisi bu yükü azaltır, yok etmez.

### 12. Köprü yol haritası

| Sürüm | Köprü | Neden o sırada |
|---|---|---|
| 0.1 | **C** | Ekosistemin temeli; `cantle bind c`; 0.1'in "mevcut kütüphaneleri kullanabilme" iddiasını kanıtlar |
| 0.2 | C++ shim, tarayıcı JS (`extern "js"` + `web.dom`) | Web hedefi ve C++ kütüphaneleri |
| 0.3 | WASI, `cbindgen` altyapısı | Sunucu/edge; Rust köprüsünün temeli |
| 0.4 | **Python** (gömme + DLPack) ve **WASM Component Model** | AI fazı; "her dil için tek köprü" |
| 0.5 | **Rust** (`cbindgen` + `staticlib`), Node N-API, QuickJS | Rust ve JS ekosistemi |
| 0.6 | JVM, .NET | Kurumsal ekosistem (son çare, ağır) |

## Dezavantajlar

- **Bakım yükü.** Her köprü kendi CI matrisini, sürüm uyumluluğunu ve hata eşlemesini ister; Python/JS/JVM sürümleri hızla değişir. "Resmi" köprü sayısı bu yüzden sınırlı tutulur (C, Python, JS, WASM önce).
- **Güvenlik iddiası zayıflar.** Yerel köprü kullanan kod, yabancı kütüphanenin bellek hatalarını devralır; `unsafe` sınırı doğrulamayı sağlar ama yabancı kodun kendi hatalarını engellemez.
- **Performans iddiası köprüde geçerli değildir.** Sıcak döngüde Python/JS çağrısı yapmak Cantle'nin hız avantajını siler; doğru desen "sıcak yolu Cantle'da, soğuk yolu köprüde" tutmaktır.
- **Dağıtım büyür.** Gömülü Python ~10–30 MB, JVM onlarca MB; tek küçük ikili hedefi bu köprülerle bozulur.
- **Öğrenme yükü.** Kullanıcı iki hata modeli, iki iş parçacığı modeli ve iki paket yöneticisiyle karşılaşabilir.
- **Hukuki karmaşıklık.** Yabancı lisanslar (GPL, AGPL) bulaşabilir; `cantle audit --licenses` uyarır ama hukuki karar kullanıcınındır.
- **"Her dil için tek köprü" vaadi 0.4'te kısmen gerçekleşir.** WASM Component Model yalnızca WASM'a derlenen alt kümeyi kapsar; GPU, iş parçacığı ve sistem çağrısı kullanan kütüphaneler dışarıda kalır.

## Alternatifler

1. **Köprü yazmayı tamamen topluluğa bırakmak.** Çekirdek küçük kalır ama ekosistem soğuk başlar; 0.1'in "mevcut kütüphaneleri kullanabilme" iddiası kanıtlanmaz. Reddedildi.
2. **Yalnızca C ABI'ye güvenmek.** Basit ve hızlıdır; ama Python, JS, JVM, .NET ekosistemlerine erişim olmaz. Katmanlı yaklaşım seçildi. Reddedildi.
3. **Yabancı kodu otomatik çevirmek (transpile).** C++→Cantle veya Python→Cantle çeviricileri caziptir; ama semantik farklar (GC, istisna, dinamik tipleme) yüzünden güvenilir değildir ve "sihir" vaadi yaratır. Reddedildi.
4. **Yalnızca WASM kum havuzu kullanmak.** En güvenli yol; ama hız ve kapsam kaybı, olgunluk sorunu. Yerel köprülerle birlikte "tercih edilen" yol olarak konumlandı. Tek başına reddedildi.
5. **Kendi paket yöneticisini yabancı paket yöneticilerinin yerine koymak.** `pip`/`npm`/`cargo` ekosistemlerini yeniden yazmak gerçekçi değildir; Cantle onları kullanır ve sürümü kilitler. Reddedildi.
6. **Her kütüphane için elle sarmalayıcı yazmak (topluluk).** Kalite yüksek olur ama ölçeklenmez; üretici + iskelet + topluluk katkısı dengesi seçildi. Reddedildi.

## Geçiş planı

- **0.1:** C köprüsü (`cantle bind c`, `extern "c"`, `Drop` sarmalayıcıları, sistem kütüphanesi bağlama), `Cantle.lock`'ta köprü türü alanı, `cantle bridge test` iskeleti.
- **0.2:** C++ shim, tarayıcı JS (`extern "js"`, `web.dom`), `cantle bind cpp` deneysel.
- **0.3:** WASI, `cbindgen` altyapısı, köprü başına CI matrisi.
- **0.4:** Python (gömme, DLPack, buffer protocol, `@export(py)`, `cantle py build`), WASM Component Model (`cantle add wasm:...`, WIT).
- **0.5:** Rust (`cantle bind rust`, `staticlib`), Node N-API, QuickJS, serbest iş parçacıklı Python.
- **0.6:** JVM, .NET (NativeAOT tercih), Lua/Ruby/PHP topluluk köprüleri.

### Açık noktalar

- Proje Planı Bölüm 16.10'daki yol haritası 0.3'te "`cbindgen` Rust, WASI" derken Bölüm 16.2'deki tablo Rust köprüsünü **0.5** olarak listeler. Bu RFC, görev tanımıyla ve 16.2 tablosuyla uyumlu olarak Rust köprüsünü **0.5**'e koyar; 0.3'te yalnızca `cbindgen` altyapısı ve WASI gelir. Plan tekilleştirilirken bu satır düzeltilmelidir.
- Görev tanımında "JS/WASM/Python 0.4" denmiş olsa da plan tarayıcı JS köprüsünü **0.2**'ye koyar (web hedefiyle birlikte). Bu RFC planı izler: tarayıcı JS 0.2, Node 0.5, WASM 0.4, Python 0.4.
