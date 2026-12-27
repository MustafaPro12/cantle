# RFC 0006: Efektler ve Eşzamanlılık

- **Durum:** Kabul edildi (0.1 taslağı) — 27 Aralık 2026
- **Yazar(lar):** Cantle Proje Ekibi
- **Tarih:** 27 Aralık 2026
- **İlgili konular:** RFC 0004 (tür sistemi), RFC 0005 (hata yönetimi), Proje Planı Bölüm 7.3, 8, 9.3

## Özet

Cantle'de bazı yetenekler **efekt** olarak fonksiyon imzasında görünür: `async` (askıya alınabilir; 0.3), `grad` (türevlenebilir; 0.4), `io` (dış dünya erişimi; 0.5'te değerlendirilecek). Efektler "püritenlik" için değil, **maliyetin ve kısıtın görünürlüğü** için vardır. **0.1'de hiçbir efekt yoktur** ve dil tek iş parçacıklıdır. 0.3'te `async` + yapılandırılmış eşzamanlılık + aktörler gelir; veri yarışsızlığı `Send`/`Sync` kısıtları, aktör izolasyonu ve `inout` dışlayıcılığıyla sağlanır. `grad` 0.4'te AI fazıyla, `io` ise 0.5'te değerlendirilir.

## Motivasyon

Bir fonksiyonun "ne yapabildiği" imzasında görünmezse, çağıran onun hakkında hiçbir şey bilemez: askıya alınıp alınamayacağını, türevlenebilir olup olmadığını, dosyaya dokunup dokunmadığını. Bu belirsizlik üç yerde bedel doğurur:

- **Eşzamanlılık:** Bir fonksiyonun engelleyip engellemediğini bilmeden görev planlamak imkânsızdır; async/sync "renk" sorunu (function coloring) buradan doğar.
- **Yapay zeka:** `grad(f)` yalnızca türevlenebilir işlemlerden oluşan fonksiyonlara uygulanabilir; türevlenemez bir işlem (`print`, rastgelelik, global mutasyon) sessizce yanlış gradyan üretmek yerine derleme zamanında reddedilmelidir.
- **Test ve güvenlik:** Dosya/ağ erişimi imzada görünürse fonksiyon test edilebilir ve kum havuzuna alınabilir hale gelir.

Cantle'nin cevabı, efektleri imzaya taşımaktır: `with async`, `with grad`, `with io`. Efektler **çıkarılır ve yazılır**: bir `async` fonksiyonu çağıran fonksiyon da `async` olur; bunu elle yazmak zorunda değilsin, araç imzada gösterir; genel (public) API'lerde açıkça yazmak zorunludur. `@noalloc` bir efekt değil, **özniteliktir**: efektler "ne yapabilirsin", öznitelikler "neyi yapamayacağını kanıtlıyorsun"dur.

### Neden 0.1'de efekt yok?

Bu sıralama bilinçlidir:

1. **Efekt sistemi, tür sisteminin en pahalı ve en çok tartışılan parçasıdır.** Efekt çıkarımı generikler, kapanışlar, arayüzler ve FFI ile etkileşir; çekirdek tür sistemi (RFC 0004) ve ödünç denetimi (RFC 0001, 0002) oturmadan eklenirse her tasarım değişikliği efekt kurallarını yeniden yazdırır.
2. **`async` bir çalışma zamanı ister.** M:N zamanlayıcı, görev yığınları, iptal ve kanallar 0.3'ün işidir; 0.1 tek iş parçacıklı, küçük çalışma zamanlı bir dildir.
3. **`grad` tensör ister.** Tensörler, biçim türleri ve `cantle-ml` 0.4'te gelir (Proje Planı Bölüm 9).
4. **`io` için önce ölçüm gerekir.** `io` efektinin her fonksiyona yayılması ergonomiye mal olabilir; 0.5'te `async` ve köprü efektlerinden (`with py`) öğrenilenlerle değerlendirilecektir.

0.1'de `with` anahtar sözcüğü ve efekt adları gramerde ayrılmıştır (RFC 0003 §8), böylece 0.3'te geriye dönük kırılma olmaz.

## Kılavuz düzeyinde açıklama

### Efekt imzada görünür

```cnt
fn kaydet(yol: String, veri: List<u8>) -> Result<(), FsError> with io {
    ...
}

fn egitim_kaybi<B: Nat>(model: Net, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Float32 with grad {
    ...
}
```

### `async` ve `await` (0.3)

```cnt
async fn veri_getir(url: String) -> Result<String, HttpHatasi> {
    let yanit = http.get(url).await?
    Ok(yanit.govde)
}

async fn main() {
    let icerik = veri_getir("https://ornek.dev").await
    print("{icerik}")
}
```

- `async fn` çağrısı bir **görev** (`Task<T>`) başlatır ve hemen döner; `await` sonucu bekler.
- `async` bir efekt olduğu için çağıran fonksiyon da `async` olur; bunu yazmak zorunda değilsin, `cantle` imzada gösterir (public API'lerde açıkça yazılır).
- Sync bir fonksiyon `async` bir fonksiyonu doğrudan çağıramaz; görev başlatmak için `Task.spawn` ya da bir `async` kapsam gerekir.

### Yapılandırılmış eşzamanlılık

```cnt
async fn uc_kaynak() -> (String, String, String) {
    let gonder = [istek("a"), istek("b"), istek("c")]
    await Task.all(gonder)             // üçü de bitince döner; biri hata verirse diğerleri iptal edilir
}

fn toplam(xs: List<Float>) -> Float {
    var s = 0.0
    par for x in xs reduce s += x      // bağımsız yinelemeler, paralel indirgeme
    s
}
```

### Aktörler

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
    print("sayaç: {sonuc}")
}
```

### Bloklayan çağrılar

```cnt
async fn dosya_isle(yol: String) -> Result<Int, FsError> {
    // senkron GÇ çağrısı ayrı iş parçacığına taşınır; zamanlayıcı bloke olmaz
    let boyut = block { fs.read_to_string(yol)?.len() }
    Ok(boyut)
}
```

### `grad` (0.4)

```cnt
fn kayip<B: Nat>(model: Net, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Float32 with grad {
    let logits = model.forward(x)          // [B, 10]
    cross_entropy(logits, y)
}

let (k, grads) = grad(kayip)(model, xb, yb)   // ileri + geri yayılım
```

`with grad` fonksiyonunda yalnızca türevlenebilir işlemler ve saf kontrol akışı vardır: `print`, dosya, rastgelelik, global mutasyon, `unsafe` yasaktır. `@no_grad` bloğu gradyan kaydını kapatır.

## Ayrıntılı tasarım

### 1. Efektlerin anlamı ve sözdizimi

- **Sözdizimi:** `fn ad(...) -> Dönüş with efekt1, efekt2 { ... }`. Efektler `with` sonrasında virgülle listelenir. Fonksiyon türleri de efekti taşır: `(A) -> B with async`, `(A) -> B with grad`.
- **Küme:** 0.1'de boş küme. 0.3'te `async`. 0.4'te `grad`, `py` (köprü efekti). 0.5'te `io` değerlendirmesi.
- **Efektler birleşir:** Bir fonksiyonun efekti, çağırdığı fonksiyonların efektlerinin birleşimidir (transitif kapanış). `async` bir fonksiyonu çağıran `async` olur; `grad` bir fonksiyonu çağıran `grad` olur (türevlenebilir işlem çağırıyorsa).
- **Çıkarım ve yazım:** Efektler derleyici tarafından çıkarılır (`cantle-effects`). Public API'lerde açıkça yazılmamışsa derleme uyarısı (`W0701`) verilir; private fonksiyonlarda yazım isteğe bağlıdır, LSP inlay ipuçları çıkarılan efekti gösterir.
- **Efektler "yetenek" değil "kısıt/maliyet"tir:** `async` askıya alınabilirliği, `grad` türevlenebilirliği, `io` dış dünya erişimini bildirir. Efektler yetki vermez (güvenlik için 0.5'teki `io` kısıtı kum havuzuyla birlikte anlam kazanır).
- **`@noalloc` ile ayrım:** `@noalloc` efekt değildir; çünkü o bir yetenek değil, derleyiciye kanıtlanan bir kısıttır. Efektler `with`, öznitelikler `@` ile yazılır.
- **Efekt polimorfizmi 0.3'te sınırlıdır:** Generik fonksiyonların efektleri somutlaşmaya göre çıkarılır; açık efekt parametresi (`with e` gibi) yoktur. Yüksek mertebeden fonksiyonlar (`map`, `filter`) çağıranın efektini somut kapanıştan devralır. Bu, `cantle-effects`'in en karmaşık parçasıdır ve 0.3 RFC'sinde ayrıntılanacaktır.

### 2. `async` modeli (0.3)

- **Görev (task):** `async fn f(...) -> T` çağrısı `Task<T>` döndürür ve görevi M:N zamanlayıcıya (Go'nun goroutine'leri gibi hafif görevler) teslim eder. Görev hemen çalışmaya başlayabilir; sonucu `await` ile alınır.
- **`await`:** Yalnızca `async` bağlamda kullanılır. Görev tamamlanana kadar çağıran görevi askıya alır; zamanlayıcı başka görevleri çalıştırır. `await` noktası bir iptal denetim noktasıdır.
- **Zamanlayıcı:** M:N — M işletim sistemi iş parçacığı, N hafif görev. Tek iş parçacıklı yerel yürütücü varsayılan; çok çekirdek için `--threads` ya da `Runtime` yapılandırması. 0.3'ün ilk sürümü tek iş parçacıklı zamanlayıcıyla gelir; çok iş parçacıklı zamanlayıcı 0.3.x'tedir.
- **Engelleyen çağrılar:** `block { ... }` bloğu içindeki senkron GÇ çağrıları ayrı bir iş parçacığına taşınır; zamanlayıcı bloke olmaz. `block` içinde `await` kullanılamaz.
- **`async main`:** Giriş noktası `async fn main()` olabilir; çalışma zamanı zamanlayıcıyı başlatır ve `main` tamamlanınca kapanır.
- **Renk sorunu:** `async` bir efekt olduğu için sync fonksiyonlar her yerden çağrılabilir kalır; async bulaşıcıdır ama **elle boyanmaz**, araç gösterir. Bu, Hylo'nun "no function coloring" hedefinin pratik bir yaklaşımıdır. Bedeli, async'in çağrı grafiğinde görünür olması ve bazı optimizasyonların (bölgelerle etkileşim, RFC 0001) daha dikkatli tasarlanmasıdır.
- **Bellek:** Askıya alınan görevin yerel değişkenleri görev yığınında yaşar; iptal edildiğinde etkin kapsamlardaki `Drop`'lar deterministik çalışır. GC yoktur: görev başına ayrı bir çöp toplayıcı yığını yoktur.

### 3. Yapılandırılmış eşzamanlılık

- **Kapsam kuralı:** Bir görev, onu başlatan sözcüksel kapsamdan kaçamaz. Kapsam bitmeden tüm görevler biter ya da iptal edilir. `async fn` gövdesi, `async { ... }` bloğu ya da `Task.scope(|s| ...)` bu kapsamı tanımlar.
- **`Task.all(baslatmalar)`:** Tüm görevlerin sonucunu demet olarak döner; biri hata verirse (ya da iptal edilirse) diğerleri iptal edilir ve ilk hata döner. `Task.all` sonuçları sırayı korur.
- **`Task.race(baslatmalar)`:** İlk tamamlananın sonucunu döner, diğerlerini iptal eder.
- **`Task.any(baslatmalar)`:** İlk başarılı (`Ok`/`Some`) sonucu döner; hepsi başarısızsa hataları toplar.
- **İptal (cancellation):** İptal işbirliğine dayanır: `await` noktalarında denetlenir; görev iptal işaretini görünce `Drop`'larını çalıştırıp `Err(İptal)` ya da özel bir `Cancelled` sonucuyla çıkar. İptal edilen görevin kaynakları deterministik olarak serbest bırakılır. İptali yok sayan (await noktası olmayan) bir görev kapsamı bloke eder; bu belgelenmiş bir sınırdır.
- **`par for`:** `par for x in xs reduce s += x` bağımsız yinelemeleri paralel çalıştırır ve sonucu indirger. `xs` `Sync`, elemanlar `Send` olmalıdır; indirgeme işlemi birleştirilebilir (associative) olmalıdır ve yarışsızlık derleyici tarafından `Send`/`Sync` ile denetlenir. 0.3'te `par for` yalnızca `List`/`Array` üzerinde ve tek bir `reduce` ile desteklenir.
- **Determinizm testi (0.5):** `@deterministic` test zamanlayıcısı mesaj sıralarını tohumla belirler ve hataları tekrar üretilebilir kılar (Vale'nin "perfect replayability" hedefinin mütevazı bir sürümü).

### 4. Aktörler

- **Tanım:** `actor Ad { var alan: T = ...; fn mesaj(...) -> ... { ... } }`. Aktör bir türdür; `Ad()` oluşturur ve bir tutamaç döner.
- **İzolasyon:** Aktörün iç durumuna dışarıdan erişilemez; yalnızca metotları mesajdır. Böylece "iki iş parçacığı aynı anda aynı veriyi değiştirir" durumu oluşamaz.
- **Mesaj sırası:** Aktör başına FIFO; bir aktör aynı anda tek bir mesajı işler (serileştirme). Aktör içinde `await` kullanılamaz (aktör metotları senkron çalışır); uzun süren işler başka aktörlere ya da görevlere devredilir. Bu, Pony'nin davranışsal referanslarının basitleştirilmiş hâlidir.
- **Gönderme:** Dönüş değeri olmayan metot çağrısı `s.artir()` bir mesaj gönderir ve hemen döner. Dönüş değeri olan metot çağrısı `await s.oku()` yanıtı bekler. `await` olmadan `s.oku()` çağrısı derleme hatasıdır (`E0702`): yanıtı okumadan çağırmak anlamsızdır.
- **`Send` zorunluluğu:** Aktörlere geçen her mesaj ve her değer `Send` olmalıdır. Bu, ya derin bir değer kopyası (taşınan değer türleri), ya `Box<T>` (sahiplik devri) ya da `Shared<T>` (değişmez, atomik sayaçlı) demektir. Ham işaretçiler, `Mutex`, CoW koleksiyonları `Send` değildir.
- **GC yok:** Aktör başına ayrı bir çöp toplayıcı yığını yoktur; aktörün sahip olduğu değerler aktör kapsamıyla yıkılır, paylaşılanlar `Shared<T>`'tır. Aktör tutamacı `s` düşürüldüğünde aktör kapanır: kuyruktaki mesajlar işlenir ya da iptal edilir, kaynaklar serbest bırakılır (kapanış kapsamı belgelenir).
- **Aktörler ve görevler:** Aktör bir çalışma zamanı varlığıdır; zamanlayıcı üzerinde çalışır. `actor` 0.3'te `async` ile birlikte gelir.

### 5. Veri yarışsızlığı neden garanti?

- **`Send`/`Sync` kısıtları:** İş parçacıkları arasında geçen değerler `Send`, paylaşılan ödünçler `Sync` olmalıdır (RFC 0004 §9). `Send` olmayan bir değeri görev sınırından geçirmek derleme hatasıdır (`E0703`).
- **Aktör izolasyonu:** İç durum mesajlarla serileştirilir.
- **`inout` dışlayıcılığı:** Aynı değere eşzamanlı iki değiştirilebilir erişim olamaz (RFC 0002).
- **`Shared<T>` değişmezdir:** Paylaşılan veri okunur; değiştirmek için `Shared<Mutex<T>>` gerekir ve kilit sırası belgelenir.
- **Üç kavram öğretilir:** kopyala (değer), devret (`Box`/`sink`), paylaş (`Shared`, değişmez). Pony'nin tam referans yetenekleri sistemi alınmaz; kanıtlanabilir yarışsızlık mümkündür ama yetenek sisteminin karmaşıklığı benimsenmeyi öldürdü.

### 6. `io` efekti (0.5'te değerlendirme)

- **Amaç:** Dosya, ağ, saat, ortam gibi dış dünya erişimini imzada göstermek; test edilebilirlik (sahte dosya sistemi) ve kum havuzu (izinsiz ağ yok) için.
- **Tasarım taslağı:** `fn kaydet(...) -> Result<(), FsError> with io`. Standart kütüphanenin `fs`/`net` fonksiyonları `with io` taşır; `with io` olmayan fonksiyon dış dünyaya dokunamaz. `io` efektinin yetki değil, **kısıt** olduğu ilkesi korunur: efekt erişim izni vermez, yalnızca erişimi görünür kılar.
- **Riskler:** `io` bulaşıcıdır; hemen her programın `main`'i `with io` olur. `async` ile birleşince efekt kümeleri büyür (`with async, io`). Bu yüzden 0.5'te ölçülecek: `io`'nun getirisi (test edilebilirlik, kum havuzu) ergonomi maliyetine değiyor mu? Değmezse yalnızca kütüphane düzeyinde "yetenek tutamacı" (`Io` nesnesi) yaklaşımına dönülebilir.
- **Kum havuzu:** 0.5'te WASM bileşenleri zaten yetenek tabanlı kum havuzundadır (RFC 0007); `io` efekti yerel kodda aynı fikri statik olarak taşımaya çalışır.

### 7. `grad` efekti (0.4)

- **Kısıt:** `with grad` fonksiyonu yalnızca türevlenebilir işlemler (tensör aritmetiği, `matmul`, `relu`, `softmax`, `cross_entropy`...) ve saf kontrol akışı içerir. `print`, dosya, rastgelelik, global mutasyon, `unsafe` yasaktır; ihlal `E0710` hatasıdır.
- **`grad(f)`:** Geri yayılım (reverse-mode) modunda türev üretir; `grad(grad(f))` (Hessian) 0.5'te. `grad` efektli bir fonksiyona uygulanmayan `grad(f)` çağrısı derleme hatasıdır.
- **`@derivative(of: fn)`:** Bir fonksiyonun türevi elle yazılır (yeni aktivasyon, sayısal kararlılık).
- **`@no_grad`:** Çıkarım (inference) modunda gradyan kaydını kapatır; bellek tasarrufu ve hız.
- **Efektlerin birleşimi:** `grad` ve `async` aynı fonksiyonda birleşebilir mi? 0.4'te `grad` fonksiyonları saf ve senkron olmalıdır; `async` + `grad` 0.5'te değerlendirilir. `@noalloc` + `grad` uyumludur (tensör işlemleri önceden ayrılmış tamponlarla yapılabilir).

### 8. Efekt çıkarımı kuralları (özet)

| Durum | Kural |
|---|---|
| Çağrı | Çağıranın efekti, çağrılanın efektini içerir |
| Kapanış | Kapanışın efekti çağırana yansır; `map` gibi fonksiyonlar efekt polimorfiktir (somutlaşmaya göre) |
| Arayüz metodu | Arayüz metodu efektini bildirir (`fn al(self) -> T with async`); uygulayan aynı ya da daha dar efektle uygulayabilir (0.3'te yalnızca aynı) |
| Public API | Efekt açıkça yazılmalı; yazılmazsa `W0701` |
| `extern` / FFI | `extern "c"` fonksiyonlar efekt taşımaz; köprü sarmalayıcıları efekti (`with py`) açıkça yazar |
| `unsafe` | Efekt değildir; `unsafe` blok efektleri kapatmaz, yalnızca ham işlemleri açar |
| `@noalloc` | Efekt değildir; `async` fonksiyon `@noalloc` olabilir (askıya alma tahsis gerektirebilir; 0.3'te askıya alan `@noalloc` fonksiyon yasaklanır) |

### 9. Tanı kodları

| Kod | Anlam | Örnek |
|---|---|---|
| `E0701` | Efekt ihlali | "`async` fonksiyon senkron bağlamda çağrılamaz; `await` ya da `Task.spawn` kullanın" |
| `E0702` | Yanıt beklenmeyen aktör çağrısı | "`s.oku()` değer döndürüyor; `await s.oku()` yazın" |
| `E0703` | `Send` olmayan değer görev/aktör sınırında | "`RcBenzeri` `Send` değil; `Shared<T>` ya da kopya kullanın" |
| `E0704` | `Sync` olmayan değer `par for`'da paylaşılmış | "`xs` `Sync` değil" |
| `E0705` | `await` olmayan bağlamda | "`await` yalnızca `async` fonksiyonda kullanılır" |
| `E0706` | `block` içinde `await` | "`block` içinde `await` kullanılamaz" |
| `E0710` | `grad` ihlali | "`print` türevlenemez; `with grad` fonksiyonunda kullanılamaz" |
| `W0701` | Public API'de eksik efekt yazımı | "`fn veri_getir` `async` efektini açıkça yazmalı" |

## Dezavantajlar

- **Efektler bulaşıcıdır.** `async` bir fonksiyonu çağıran her fonksiyon `async` olur; `io` eklenirse hemen her şey `io` olur. Bu, gizli kontrol akışının tersi bir maliyettir: görünürlük için yazım yükü.
- **Efekt polimorfizmi karmaşıktır.** Yüksek mertebeden fonksiyonlarda efekt çıkarımı, tür çıkarımıyla iç içe geçer; 0.3'ün ilk sürümünde bazı durumlar (generik arayüz metotları, kapanış döndüren fonksiyonlar) sınırlı olacaktır.
- **`async` çalışma zamanı getirir.** M:N zamanlayıcı, görev yığınları ve kanallar çalışma zamanının boyutunu büyütür; "merhaba dünya < 2 ms" hedefi `async` kullanmayan programlar için korunur, `async` programlar için biraz daha yüksektir.
- **İptal işbirliğine dayanır.** `await` noktası olmayan görev iptal edilemez; kapsam kapanışı beklemek zorunda kalabilir.
- **Aktörlerde `await` yoktur.** Aktör metotları senkron çalışır; uzun süren işler için ek tasarım (işçi aktörler, görevler) gerekir.
- **`par for` sınırlıdır.** 0.3'te yalnızca `List`/`Array` + `reduce`; genel paralel indirgeme ve iş paylaşımı 0.4+'tedir.
- **`grad` + `async` birleşimi 0.4'te yoktur.** Dağıtık eğitim gibi senaryolar 1.x'e kalır (Proje Planı Bölüm 9.7).
- **`io` 0.5'e kadar yoktur.** 0.5'ten önce dosya/ağ erişimi imzada görünmez; test edilebilirlik kütüphane düzeyindeki soyutlamalarla (sahte `Fs` arayüzü) sağlanır.

## Alternatifler

1. **Efekt sistemi hiç olmasın (her şey serbest).** Basittir; ama async renk sorunu çözülemez, `grad` güvenliği tür düzeyinde denetlenemez, `io` görünmez olur. Reddedildi.
2. **Tam doğrusal efekt sistemi (Koka/Effekt tarzı, satır polimorfizmi).** Güçlü ve zariftir; ama tür hatalarını ve derleyici karmaşıklığını ciddi biçimde artırır, öğrenme eğrisini dikleştirir. Cantle'nin ihtiyacı olan üç-dört somut efekt için aşırı genel. Reddedildi (1.x'te araştırma konusu olabilir).
3. **Async/sync ayrı sözdizimi ve elle renklendirme (Rust/JS tarzı).** Kanıtlanmıştır; ama "renk" yazım yükü ve kütüphane ekosistemini ikiye böler. `async` efektinin çıkarımı tercih edildi. Reddedildi.
4. **Yeşil iş parçacıkları (Go tarzı, her fonksiyon askıya alınabilir).** Renk sorunu yoktur; ama her çağrının maliyeti ve çalışma zamanı karmaşıklığı artar, FFI ve `@noalloc` sınırları zorlaşır. Açık `async` efekti seçildi. Reddedildi.
5. **Aktörler yerine paylaşılan bellek + kilitler (Java/Go tarzı).** Tanıdıktır; ama veri yarışı riski dil düzeyinde kapanmaz. Aktörler + `Send`/`Sync` seçildi. Reddedildi.
6. **Pony tarzı tam referans yetenekleri.** Veri yarışsızlığını kanıtlar; ama yetenek karmaşıklığı benimsenmeyi öldürdü. Üç kavram (kopyala, devret, paylaş) seçildi. Reddedildi.
7. **`io` efektini 0.1'e almak.** Test edilebilirlik için cazip; ama çekirdek oturmadan efekt eklemek tasarımı kilitler. 0.5'e bırakıldı. Reddedildi.

## Geçiş planı

- **0.1:** Efekt yok; tek iş parçacıklı; `with` ve efekt adları gramerde ayrılmış.
- **0.2:** `cantle-effects` crate'inin iskeleti; efekt çıkarımı için tip veri yapıları; `any` ve `Send`/`Sync` altyapısı. Kullanıcıya görünen efekt yok.
- **0.3:** `async`/`await`, M:N zamanlayıcı (önce tek iş parçacıklı), yapılandırılmış eşzamanlılık (`Task.all/race/any`, `block`, `par for`), aktörler, `Send`/`Sync` denetimi. `region` ile etkileşim (askıya alınan görevde bölge ödüncü yasak).
- **0.4:** `grad` efekti, `@derivative`, `@no_grad`; `py` köprü efekti (RFC 0007).
- **0.5:** `io` efekti değerlendirmesi (kabul/ret RFC'si); `@deterministic` test zamanlayıcısı; `async` + `grad`.
- **1.0 sonrası:** Efekt satır polimorfizmi ve dağıtık eşzamanlılık 1.x araştırma konusudur.
