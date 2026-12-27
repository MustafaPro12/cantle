# RFC 0002: Parametre Modları — `let`, `inout`, `sink`

- **Durum:** Kabul edildi (0.1 taslağı) — 27 Aralık 2026
- **Yazar(lar):** Cantle Proje Ekibi
- **Tarih:** 27 Aralık 2026
- **İlgili konular:** RFC 0001 (bellek modeli), Proje Planı Bölüm 5.3 ve 6.3

## Özet

Cantle'de bir fonksiyon parametresi üç moddan birini taşır: **`let`** (varsayılan; salt-okunur ödünç, kopya yok), **`inout`** (dışlayıcı, değiştirilebilir ödünç; çağrı yerinde `&x` yazılır) ve **`sink`** (sahiplik devri; çağıran değeri bir daha kullanamaz). Modlar hem fonksiyon imzasında hem çağrı yerinde görünür; ömür yazılmaz. Bu RFC modların çağrı yerindeki sözdizimini, ödünç ve dışlayıcılık kurallarını, döngü ve kapsam davranışını ve hata örneklerini tanımlar.

## Motivasyon

Değer semantiğinin püf noktası, büyük bir değeri fonksiyona verirken kopyalamamaktır. Rust bunu `&T`, `&mut T` ve taşıma ile çözer; ama aynı iş için ömür parametreleri de yazmak gerekir. Swift `inout` parametresini kopyala-geri-yaz (copy-in/copy-out) semantiğiyle ele alır ve `inout` argümanı çağrı yerinde `&` ile işaretlenir; C++ referansları ise çağrı yerinde tamamen görünmezdir ve niyeti gizler.

Cantle, Hylo'nun kanıtladığı modeli sadeleştirerek alır: üç mod, çağrı yerinde yalnızca `inout` için bir işaret (`&x`), ömür sözdizimi yok. Amaç:

- **Kopya yok:** `let` ve `inout` kopya üretmez; `sink` sahipliği taşır, sayaç artırmaz.
- **Niyet görünür:** Fonksiyon imzası "bu değeri değiştireceğim" mi, "sahipliğini alacağım" mı diyor, açıkça yazar.
- **Sürpriz yok:** Çağrı yerinde `&x` gören okur, `x`'in bu çağrı süresince değişebileceğini bilir. `sink` için ek işaret yoktur; çünkü taşımanın görünürlüğü derleyicinin "buradan sonra `x` kullanılamaz" diyen hata mesajıdır.
- **Veri yarışı yok:** `inout` dışlayıcılığı, aynı değere eşzamanlı iki değiştirilebilir erişimi tür düzeyinde engeller; bu, 0.3'teki `Send`/`Sync` denetiminin de temelidir.

## Kılavuz düzeyinde açıklama

### Üç mod, üç niyet

```cnt
struct Tampon { veri: List<u8> }

fn uzunluk(b: Tampon) -> Int { b.veri.len() }             // let (varsayılan): ödünç
fn ekle(inout b: Tampon, bayt: u8) { b.veri.push(bayt) }  // inout: değiştirir
fn tuket(sink b: Tampon) -> List<u8> { b.veri }           // sink: sahipliği alır

fn main() {
    var b = Tampon(veri: [])
    ekle(&b, 1)                // &b: inout çağrı işareti
    let n = uzunluk(b)         // işaret yok: ödünç
    let veri = tuket(b)        // işaret yok: sahiplik b'den veri'ye geçti
    print("{n} bayt, {veri.len()} öğe")
}
```

- **Varsayılan mod `let`'tir.** Parametreye `let` yazmak isteğe bağlıdır; açıklık gerektiğinde (ör. `fn ilk_nokta(n: let List<Nokta>)`) yazılabilir. `let` parametresi fonksiyon içinde değiştirilemez, saklanamaz, dışarı kaçamaz.
- **`inout` çağrı yerinde `&x` ister.** `&x` bir "adres alma" değildir; "bu çağrı süresince `x`'i dışlayıcı olarak ödünç veriyorum" demektir. `&` yalnızca `inout` parametrelerde kullanılır; `let` parametreye `&x` yazmak derleme hatasıdır (`E0308`).
- **`sink` çağrı yerinde işaret istemez.** `tuket(b)` yazınca `b` taşınır. Taşınan değişken derleyici tarafından "taşındı" işaretlenir; sonraki kullanım `E0301` hatasıdır.

### Değiştiren ve tüketen metotlar

Alıcı (`self`) aynı üç modu kullanır: varsayılan `self` salt-okunur ödünçtür; `inout self` değiştirir; `sink self` tüketir.

```cnt
impl Tampon {
    fn bos_mu(self) -> Bool { self.veri.len() == 0 }          // let self
    fn temizle(inout self) { self.veri.clear() }              // var b gerekir: b.temizle()
    fn icine_al(sink self) -> List<u8> { self.veri }          // b.icine_al(): b taşınır
}

fn main() {
    var b = Tampon(veri: [1, 2])
    b.temizle()                 // inout self: b var olmalı
    let v = b.icine_al()        // sink self: b artık kullanılamaz
}
```

Not: Proje Planı Bölüm 12.3'teki arayüz örneğinde `fn gorunum(borrow self)` yazımı geçmektedir; bu, `let self` için eski bir yazımdır ve kanonik biçim **modsuz `self`**tir. Örnek, dil referansı yazılırken düzeltilecektir (bkz. "Açık noktalar").

### Yinelemede modlar

```cnt
@noalloc
fn hareket(dunya: inout World, dt: Float) {
    for (p, v) in dunya.query(inout Position, let Velocity) {
        p.x += v.x * dt        // p: inout öğe; v: let öğe
    }
}
```

`for x in xs` koleksiyonu `let` ödünç alır (salt okuma). Öğeleri değiştirmek için `for x in &xs` yazılır; koleksiyon döngü süresince `inout` ödünçtür ve yapısal olarak değiştirilemez (ekleme/çıkarma yok).

## Ayrıntılı tasarım

### 1. Parametre modlarının semantiği

| Mod | Çağrı yeri | Kopya | Çağıranın değeri | Fonksiyon içinde | Ömür |
|---|---|---|---|---|---|
| `let` (varsayılan) | `f(x)` | Yok | Değişmez, kullanılabilir kalır | Salt okuma; alanı da ödünçtür | Çağrı süresi |
| `inout` | `f(&x)` | Yok | Çağrı süresince kilitli; sonra kullanılabilir | Okuma + yazma | Çağrı süresi |
| `sink` | `f(x)` | Yok | **Taşınır**; artık kullanılamaz | Sahip; döndürebilir, saklayabilir, yıkabilir | Fonksiyonun sorumluluğunda |

- `let` ve `inout` **ödünçtür**: değer çağıranda kalır. `inout` gerçek bir ödünçtür (Swift'inki gibi kopyala-geri-yaz değildir): fonksiyon içindeki değişiklikler aynı bellekte yapılır, çağrı dönerken ikinci bir kopya yazılmaz. Bu yüzden `inout` parametresinin adresini almak (ham işaretçiye çevirmek) yalnızca `unsafe` içinde ve gerekçeyle mümkündür.
- `sink` **sahiplik devridir**: fonksiyon değeri istediği yere koyabilir (koleksiyona, `Box`'a, `Shared`'a, `region`'a), döndürebilir ya da yıkabilir. Çağıranın eski değişkeni taşınmış sayılır.
- **İade edilen değer:** Fonksiyonlar değer döndürür (`-> T`), taşıma ile. 0.1'de "ödünç döndürme" (`-> let T`) yalnızca parametreye bağlanan ödünçler için çıkarılır (RFC 0001 §3); `inout` döndürme 0.3'te projeksiyon kurallarıyla gelecektir.
- **Varsayılan argümanlar** 0.1'de yoktur; `sink` ve `inout` parametreler zaten çağrı yerinde açık yazılır.

### 2. Çağrı yeri kuralları

Bir çağrı `f(a1, a2, ...)` için:

1. **Argümanlar soldan sağa değerlendirilir.** Geçici değerler (ör. `f(&Nokta(x: 1.0, y: 2.0))`) ifade sonuna kadar yaşar; geçici bir değere `&` verilebilir, çağrı süresince yaşadığı için güvenlidir.
2. **Tüm ödünçler çağrı süresince etkindir.** `f(&x, x)` ve `f(x, &x)` ikisi de `E0304` hatasıdır: `x` aynı çağrıda hem `inout` hem başka bir modla kullanılamaz. Aynı şekilde `f(&x, &x)` de reddedilir; `inout` tektir.
3. **`&` yalnızca `inout` parametreye gider.** `let` parametreye `&x` (`E0308`), `inout` parametreye `&`'sız `x` (`E0307`) hata verir.
4. **`&x` için `x` değiştirilebilir olmalıdır.** `let x = ...` ile tanımlanmış bir değişken `&x` ile verilemez (`E0303`); `var x` gerekir. Alanlar için de aynı kural: `&s.alan` ancak `s` `var` ise geçerlidir.
5. **Yöntem çağrısı:** `b.temizle()` (`inout self`) için `b` `var` olmalıdır; `b.icine_al()` (`sink self`) `b`'yi taşır. Zincirleme çağrıda `a.f().g()` ara değer geçicidir ve `inout`/`sink` alıcı olarak kullanılabilir.
6. **Taşınmış değer argüman olamaz.** `tuket(b)` sonrası `uzunluk(b)` yazmak `E0301`'dir. Aynı çağrıda aynı değişken iki `sink` parametreye verilemez.
7. **Operatörler** sıradan fonksiyon çağrısıdır: `a + b` `let` alır; `a += b` derleyicinin desugaring'iyle `inout a` alır; `x` `let` ise `x += 1` derleme hatasıdır.

### 3. Ödünç kuralları ve dışlayıcılık

- **Bir `inout` ödünç etkinken kaynağa başka erişim yoktur.** Çağrı süresince `x` okunamaz, yazılamaz, başka bir fonksiyona verilemez, alanına erişilemez. Bu, Rust'ın "exclusive borrow" kuralının aynısıdır ve veri yarışını kaynakta engeller.
- **Birden çok `let` ödünç aynı anda geçerlidir.** `uzunluk(b) + uzunluk(b)` sorunsuzdur; ikisi de salt okumadır.
- **İç içe çağrıda ödünç aktarımı:**
  - Bir `inout` parametreyi başka bir `inout` parametreye `&b` ile vermek **yeniden ödünçtür (reborrow)**. İç çağrı döner dönmez dış ödünç kaldığı yerden sürer; `b` yine kullanılabilir.
  - Bir `sink` parametreyi `let` parametreye vermek ödünçtür; `sink` parametreyi `sink` parametreye vermek taşımadır (artık eski parametre kullanılamaz).
  - Bir `let` parametre yalnızca `let` olarak aktarılabilir; `&b` (`inout`) ve `sink` olarak aktarılamaz (`E0302`).
- **Alan bazlı ödünç (0.1 sınırı):** 0.1'de bir struct'ın ayrık alanlarına aynı anda `&s.x` ve `&s.y` vermek desteklenmez; tüm `s` ödünçlenmiş sayılır. Ayrık alan ödünçleri 0.3'te değerlendirilecektir. Bu, 0.1'de bazı kodların iki alanı ayrı yerel değişkenlere kopyalamasını gerektirebilir; bedeli açıktır.
- **Dilimler ve görünümler:** `StringView`, `TensorView` ve dilimler ödünç içeren türlerdir; `let` parametre olarak alınabilir, ama saklanamaz (0.1). `let` ödünç içeren bir değeri `sink` ile döndürmek `E0310`'dur (kaçan ödünç).

### 4. Döngü ve kapsam kuralları

- **`for x in xs`**: `xs` döngü boyunca `let` ödünçtür. Döngü gövdesinde `xs`'i değiştirmek (push, remove, alan atama) `E0305` hatasıdır. Aynı anda `&xs` almak da yasaktır.
- **`for x in &xs`**: `xs` döngü boyunca `inout` ödünçtür; `x` öğeye `inout` erişimdir. Döngü gövdesinde `xs.push(...)` gibi **yapısal** değişiklikler yasaktır (yineleme geçersiz olur); öğelerin alanlarını değiştirmek serbesttir.
- **`while` ve `loop`**: Koşul ifadesi her turda yeniden değerlendirilir; koşuldaki ödünçler koşulun sonunda biter. `while x < xs.len()` gibi koşullar sorunsuzdur. Koşulda `inout` ödünç kullanmak (ör. `while xs.pop() != None`) 0.1'de desteklenmez; `loop` + `break` önerilir.
- **Döngü içinde ödünç kaçamaz:** Döngü gövdesinde alınan `&x` yalnızca o turun ifadesi süresince yaşar; bir değişkene atanamaz (`let r = &x` derleme hatası, `E0309`).
- **Kapsam sonu:** `inout` ödünç çağrı dönüşünde biter; `sink` taşınan değerin yıkımı yeni sahibinin kapsamında olur. Döngü içinde `sink` ile taşınan bir değişken döngünün sonraki turunda kullanılamaz (`E0301`); her turda yeniden atanması gerekir.
- **`return`, `?`, `break`:** Çıkış yollarında etkin ödünçler bırakılır; yıkılacak yerel değerlerin sırası deterministiktir. `inout` parametre üzerinden yapılan değişiklikler çıkışta geri alınmaz (ödünç gerçek bellekte çalışır).

### 5. Kapanışlar (closures)

- Bir kapanış, çevresindeki değişkenleri ya `let` ödünçle ya da `sink` (taşıma) ile yakalar. `inout` yakalama 0.1'de yoktur; bir kapanışın dış değişkeni değiştirmesi gerekiyorsa değer `sink` ile kapanışa taşınır ya da 0.3'teki `Cell`/`Signal` gibi hücreler kullanılır.
- `let` yakalayan bir kapanış, yakaladığı değişkenden uzun yaşayamaz (`E0306`). Kapanışı dışarı döndürmek veya bir koleksiyonda saklamak istiyorsan yakalanan değerleri `sink` ile taşı.
- Kapanışın hemen çağrıldığı (ör. `xs.map(|x| x + 1)`) durumlarda ödünç yalnızca çağrı süresince yaşar; bu, iteratör adaptörlerinin sıfır maliyetli olmasını sağlar.

### 6. Hata örnekleri

```cnt
fn main() {
    let x = 1
    artir(&x)                  // E0303: `x` değişmez; `var x` olmalı
}
fn artir(inout n: Int) { n += 1 }
```

```cnt
fn iki(inout a: Int, inout b: Int) { a += b }

fn main() {
    var x = 1
    iki(&x, &x)                // E0304: `x` aynı çağrıda iki kez `inout` verilemez
}
```

```cnt
fn main() {
    var xs = [1, 2, 3]
    for x in xs {
        xs.push(x)             // E0305: döngü sürerken `xs` değiştirilemez
    }
}
```

```cnt
fn uzunluk(b: Tampon) -> Int { b.veri.len() }

fn main() {
    var b = Tampon(veri: [1])
    ekle(&b, 2)
    let n = uzunluk(b)
    let veri = tuket(b)
    print("{n} {veri.len()}")
    print("{b.veri.len()}")    // E0301: `b` taşındı
}
```

```cnt
fn al(inout b: Tampon) {
    let r = &b               // E0309: ödünç bir değişkende saklanamaz
}
```

Tipik tanı biçimi:

```
hata[E0301]: `b` taşındı; burada kullanılamaz
  --> src/main.cnt:9:13
   |
 6 |     let veri = tuket(b)
   |                      - `b` burada `tuket`'e taşındı (sink)
   |
 9 |     print("{b.veri.len()}")
   |             ^ `b` artık geçersiz
   |
yardım: değeri kullanmaya devam etmek için `tuket(&b)` ile ödünç ver ya da `b.clone()` kullan
```

### 7. Tanı kodları

| Kod | Anlam |
|---|---|
| `E0301` | Taşınmış değerin kullanımı |
| `E0302` | Ödünç sürerken çakışan erişim (okuma/yazma) |
| `E0303` | `inout` argümanı değişmez (`let`) değişkene verilmiş |
| `E0304` | Aynı değer aynı çağrıda iki kez ödünçlenmiş |
| `E0305` | Döngü sürerken koleksiyon yapısal olarak değiştirilmiş |
| `E0306` | `let` yakalayan kapanış kaynağından uzun yaşıyor |
| `E0307` | `inout` parametreye `&` olmadan argüman verilmiş |
| `E0308` | `let` parametreye `&x` verilmiş |
| `E0309` | Ödünç bir değişkende saklanmış |
| `E0310` | Ödünç döndürülmüş / kaçmış |

### 8. Hylo, Swift, Rust ve C++ ile karşılaştırma

| Konu | Rust | Swift | C++ | Hylo | Cantle |
|---|---|---|---|---|---|
| Salt-okunur ödünç | `&T` | Varsayılan (kopya) | `const T&` | `let` | `let` (varsayılan, işaretsiz) |
| Değiştirilebilir ödünç | `&mut T` | `inout T`, çağrıda `&x` | `T&` (gizli) | `inout T`, çağrıda `&x` | `inout T`, çağrıda `&x` |
| Sahiplik devri | Taşıma (işaretsiz) | Yok (kopya/ARC) | `std::move` (işaretsiz) | `sink` | `sink` (işaretsiz) |
| Ömür yazımı | Zorunlu | Yok | Yok | Yok | Yok |
| `inout` semantiği | Gerçek ödünç | Kopyala-geri-yaz | Gerçek referans | Gerçek ödünç | Gerçek ödünç |
| Dışlayıcılık | Derleyici denetler | Çalışma zamanı denetimi (Swift 5) | Yok | Derleyici denetler | Derleyici denetler |
| Kapanışta değiştirme | `FnMut` | Referans yakalama | Referans yakalama | Sınırlı | 0.1'de yok; `sink` ya da `Cell` (0.3) |

## Dezavantajlar

- **`&x` çağrı yerinde gürültü ekler.** C++'ın gizli referanslarına alışkın geliştirici için ilk başta fazla görünür; ama niyeti okunur kılar ve Rust'ın `&mut` işaretinden daha kısadır.
- **`sink` çağrı yerinde işaretsizdir.** `tuket(b)` okurken `b`'nin taşındığı hemen görülmez; kullanım sonrası hata mesajı bunu telafi eder. Alternatif (çağrıda `move b` yazmak) daha açık olurdu ama ek sözdizimi getirirdi.
- **Ayrık alan ödünçleri 0.1'de yoktur.** `&s.x` ve `&s.y`'yi birlikte vermek isteyen kod önce kopyalamak ya da yeniden düzenlemek zorunda kalır.
- **Kapanışlarda `inout` yakalama yoktur.** UI olay işleyicileri gibi "dışarıdaki durumu değiştir" senaryoları 0.1'de `sink` taşıma veya 0.3'teki `Cell`/`Signal` ile çözülür; bu, bazı kodların daha dolaylı yazılmasına yol açar.
- **Yeniden ödünç ve taşıma etkileşimi öğrenme gerektirir.** `sink` bir parametreyi başka bir `sink`'e vermek onu tüketir; zincirleme çağrılarda hangi değerin hâlâ kullanılabilir olduğunu izlemek deneyim ister.
- **0.1 sınırları geçici karmaşıklık yaratır.** Projeksiyon ve alan ödünçleri 0.3'e bırakıldığı için 0.1 kodu bazen daha verbose olur; bu bilinçli bir "önce güven, sonra ergonomi" sıralamasıdır.

## Alternatifler

1. **Çağrı yerinde `inout x` yazmak.** Proje Planı Bölüm 25'te değerlendirilmiş, `&x` önerilmiş; `&x` daha kısa ve Rust/C/C++ aşinalığına yakındır. Reddedildi (şimdilik).
2. **C++ tarzı gizli referans parametreleri.** Çağrı yerinde değiştirme görünmez olur; okurun iki dosya arasında gidip gelmesi gerekir. Reddedildi.
3. **Rust tarzı açık `&T` / `&mut T` + ömür parametreleri.** Kanıtlanmıştır ama ömür yazımı ve işaret gürültüsü Cantle'nin tezini zayıflatır. Reddedildi.
4. **Swift tarzı kopyala-geri-yaz `inout`.** Kopya maliyetini gizler ve iç içe çağrılarda çalışma zamanı dışlayıcılık denetimi gerektirir. Reddedildi.
5. **Yalnızca değer + taşıma (mod yok).** Basittir; ama her büyük değer için kopya ya da geri döndürme gerekir. Reddedildi.
6. **Ödüncü dilin her yerine yaymak (her atamada referans).** Rust'ın yazım yükünün kaynağıdır. Reddedildi.

## Geçiş planı

- **0.1:** Üç mod, `&x` işareti, alıcı modları, döngü/kapsam kuralları, kapanışlarda `let`/`sink` yakalama. `inout` döndürme, alan bazlı ayrık ödünçler ve kapanışta `inout` yakalama yoktur.
- **0.2:** Ergonomi çalışması: 10 program Rust ve Cantle ile yazılır; `&x` sayısı, ilk derleme hataları ve düzeltme süresi ölçülür. Kazanç yeterli değilse mod sözdizimi sadeleştirilir (ör. `inout` çağrı işareti yeniden değerlendirilir).
- **0.3:** `inout` alan ödünçleri (projeksiyonlar), `inout` döndürme, kapanışlarda `Cell`/`Signal` ile paylaşılan değiştirme.
- **1.0 sonrası:** Mod sözdizimindeki kırıcı değişiklikler yalnızca edition ile.

### Açık noktalar

- **Kapatıldı (27 Aralık 2026):** Proje Planı §12.3'teki örnek kanonik `self` yazımına çevrildi. `borrow self` 0.1'de `self` ile eşdeğer bir takma ad olarak kabul edilir (bkz. Dil Referansı T-31, S-02); ayrı bir mod değildir.
- **Kapatıldı:** `for x in &xs` sözdizimi Dil Referansı §8'e işlendi; ECS `query(inout ..., let ...)` biçimiyle birlikte geçerlidir.
