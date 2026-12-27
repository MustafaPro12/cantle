# RFC 0001: GC'siz Bellek Modeli

- **Durum:** Kabul edildi (0.1 taslağı) — 27 Aralık 2026
- **Yazar(lar):** Cantle Proje Ekibi
- **Tarih:** 27 Aralık 2026
- **İlgili konular:** RFC 0002 (parametre modları), ADR 0002 (GC'siz bellek modeli kararı), Proje Planı Bölüm 6

## Özet

Cantle'de çöp toplayıcı (garbage collector, GC) yoktur ve bu, sonradan kapatılabilen bir seçenek değil dilin temelidir. Bellek; **değer semantiği** (varsayılan), **copy-on-write (CoW) koleksiyonlar**, **`let` / `inout` / `sink` parametre modları**, **derleyicinin çıkardığı ömürler**, **`Box<T>`**, **`Shared<T>` / `Weak<T>`**, **`Drop`** ve **`@noalloc`** doğrulamasıyla yönetilir. Döngüsel grafikler için 0.1'de `Shared`/`Weak`, 0.2'de `region`/`Arena<T>` + jenerasyonlu `Id<T>` tutamaçları gelir.

Bu RFC, modelin bütününü ve bu araçların hangi maliyetle ne kazandırdığını tanımlar; parametre modlarının ayrıntılı kuralları RFC 0002'dedir.

## Motivasyon

Bir programın "ne kadar sürer?" ve "ne kadar yer kaplar?" sorularının cevabı, GC'li dillerde çalışma zamanının kararına bağlıdır. Bu, Cantle'nin hedeflediği alanlarda doğrudan bir ürün sorununa dönüşür:

- **Oyunlarda** kare bütçesi 16,6 ms (60 fps) veya 8,3 ms (120 fps)'tir; bir GC duraklaması kare atlatır.
- **Seste** toplayıcı duraklaması çıtırtıdır; **robotikte** geç kalan kontrol adımıdır; **sunucuda** p99 gecikme kuyruğunu bozar.
- **Gömülü, wasm ve GPU çekirdeklerinde** GC'nin çalışma zamanı ve meta verisi ciddi bir yüktür; bazı ortamlarda hiç yoktur.
- **Yapay zeka çıkarımında** bellek tepe noktasının öngörülebilir olması, modelin cihaza sığıp sığmayacağını belirler.

Rust, on yılda GC olmadan bellek güvenliğinin mümkün olduğunu kanıtladı. Cantle bu kanıtı temel alır ama Rust'ın bedelini de kabul eder: her yerde ömür yazmak, ödünç denetleyicisiyle mücadele, `Rc<RefCell<T>>` kaçışları ve async ile birleşince karmaşıklaşan ödünçler. Cantle'nin tezi şudur: **Rust'ın hızı, Rust'ın yazım yükünün büyük kısmı olmadan.** Bunu, ödünç denetimini her satıra yaymak yerine değer semantiği, parametre modları ve çıkarılan ömürlerle günlük kodu sade tutup denetimi sınırlara (paylaşım, bölge, FFI) yoğunlaştırarak dener.

Bu RFC'nin alternatifi olan "sonra GC ekleriz" yaklaşımı bilinçli olarak reddedilmiştir: GC'li bir çalışma zamanı üzerine kurulan bir dil, GC'sizliği sonradan geri getiremez; çünkü dilin tür sistemi, kütüphaneleri ve ABI'si ona göre şekillenir.

## Kılavuz düzeyinde açıklama

### Her şey bir değerdir

`struct`, `enum`, `List`, `Map`, `Set`, `String` ve demetler değer türüdür: stack'te ya da satır içinde yaşar, atama kopyadır ve kapsam sonunda deterministik olarak yıkılır. Koleksiyonlarda kopya O(1)'dir; çünkü tampon copy-on-write ile paylaşılır ve yalnızca biri değiştirdiğinde gerçek kopya doğar.

```cnt
var a = [1, 2, 3]
var b = a            // O(1): aynı tampon paylaşılır (copy-on-write)
b.push(4)            // burada kopyalanır; a hâlâ [1, 2, 3]
```

### Parametre modları: kopya yok, sürpriz yok

Bir değeri fonksiyona verirken kopyalamak istemeyiz. Üç mod vardır: varsayılan `let` salt-okunur ödünçtür, `inout` değiştirilebilir ödünçtür (çağrı yerinde `&x` yazılır), `sink` sahipliği devralır.

```cnt
struct Tampon { veri: List<u8> }

fn uzunluk(b: Tampon) -> Int { b.veri.len() }             // ödünç: kopya yok
fn ekle(inout b: Tampon, bayt: u8) { b.veri.push(bayt) }  // yerinde değiştirir
fn tuket(sink b: Tampon) -> List<u8> { b.veri }           // sahipliği devralır

fn main() {
    var b = Tampon(veri: [])
    ekle(&b, 1)
    let n = uzunluk(b)
    let veri = tuket(b)        // b artık kullanılamaz
    print("{n} bayt, {veri.len()} öğe")
}
```

### Ömür yazılmaz

Cantle'de ömür (lifetime) parametresi yoktur. Derleyici her ödünçün "bölgesini" (borrow region) çıkarır ve tek bir temel kuralı denetler: **bir ödünç, ödünç aldığı değerden daha uzun yaşayamaz.** Değer döndürmek her zaman güvenlidir; ödünç döndürmek de mümkündür, çünkü derleyici ödüncü parametreye bağlar. Kaçan (escape eden) bir ödünç derleme hatasıdır:

```cnt
fn yerel_referans() -> let Nokta {
    let p = Nokta(x: 1.0, y: 2.0)
    p            // HATA[E0310]: p bu kapsamın sonunda yok edilecek
}
```

### Özyinelemeli türler için `Box<T>`

Bir tür kendini doğrudan içeremez (sonsuz boyut); `Box<T>` tek bir heap sahipliği verir ve tek bir `free` ile yıkılır.

```cnt
enum Liste {
    Bos,
    Dugum(deger: Int, sonraki: Box<Liste>),
}
```

### Paylaşılan ve döngüsel grafikler: `Shared<T>` / `Weak<T>`

Paylaşılan, **değişmez** sahiplik `Shared<T>`'tır; `clone()` atomik sayacı artırır. Döngüyü `Weak<T>` kırar: sahiplik vermez, `upgrade()` ile `Option<Shared<T>>` döner.

```cnt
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
    Shared.new_cyclic(|kok_zayif| Ebeveyn {
        ad: "kök",
        cocuklar: [Shared.new(Cocuk(ad: "yaprak", ebeveyn: kok_zayif))],
    })
}
```

Paylaşılan veriyi değiştirmek istersen `Shared<Mutex<T>>` (çok iş parçacıklı) veya `Shared<Cell<T>>` (tek iş parçacıklı, 0.3) kullanılır.

### Toplu sahiplik: `region` (0.2)

Döngüsel grafiklerin en hızlı ve en öngörülebilir yolu bölgelerdir. Hepsi tek bir bölgede yaşar, blok bitince tek hamlede silinir; düğümler arası bağlar jenerasyonlu `Id<T>` tutamaçlarıyla kurulur.

```cnt
struct Dugum {
    deger: Int,
    komsular: List<Id<Dugum>>,     // indeks + jenerasyon: güvenli, GC'siz, önbellek dostu
}

fn grafik_isle() {
    region g {
        let a = g.alloc(Dugum(deger: 1, komsular: []))
        let b = g.alloc(Dugum(deger: 2, komsular: []))
        a.komsular.push(b.id())
        b.komsular.push(a.id())    // döngü, ama sorun değil
        gez(a)
    }   // tüm grafik tek hamlede serbest
}
```

`region` 0.1 kapsamında değildir; 0.2'de gelir. Cantle UI'ın ağaç yapısı ve oyun ECS'si de bu modele dayanır.

### Sıcak yollar: `@noalloc`

`@noalloc` özniteliği, bir fonksiyonun (ve çağırdıklarının) heap tahsisi yapamayacağını derleyiciye kanıtlatır. Oyun döngüsü, ses, fizik, çekirdek döngüler ve GPU çekirdekleri bu kurala tabidir.

```cnt
@noalloc
fn kare_adimi(fizik: inout Fizik, dt: Float) {
    for (p, v) in fizik.parcaciklar {     // ödünç yineleme: tahsis yok
        p.x += v.x * dt
        p.y += v.y * dt
    }
}
```

## Ayrıntılı tasarım

### 1. Değer türleri ve kopyalama

Bir tür, değer semantiğiyle kullanılabilir olmak için `Clone` davranışına sahip olmalıdır. Ayrıntılar:

- **Kopya derin değil, CoW'dir.** `List<T>`, `Map<K, V>`, `Set<T>`, `String` ve `StringBuilder` tamponu referans sayımlı (atomik olmayan, tek iş parçacıklı) bir başlıkla paylaşır. Kopya, başlığı ve sayacı çoğaltır; yazma anında tampon "tek sahip mi?" diye denetlenir, değilse kopyalanır. Bu, `a = b` yazımını ucuz tutarken `a`'nın sonradan değişmesinin `b`'yi etkilememesini garanti eder.
- **CoW sayacı atomik değildir.** Bu yüzden bu değerler tek iş parçacıklıdır; iş parçacıkları arasında paylaşmak için `Shared<T>` (değişmez) veya `Mutex<T>` (değiştirilebilir) gerekir. Sayaç atomik olsaydı her kopya bir atomik işlem öderdi; Cantle bunu bilinçli olarak `Shared<T>`'a erteler.
- **Küçük değerler satır içidir.** `struct Nokta { x: Float, y: Float }` 16 bayttır, işaretçi yoktur. Derleyici, `cantle-opt` içindeki kaçış analiziyle stack'te kalabilecek `Box`'ları da stack'e indirebilir.
- **Açık kopya `clone()` ile yapılır**; CoW zaten paylaşımlıyken yazmayı tetikler. `@derive(Clone)` üye türlerin `Clone`'unu çağıran bir uygulama üretir; `@derive(Clone)` olmayan bir tür kopya gerektiren yerde derleme hatası verir (`E0330`).
- **Taşıma (move) kopyadan ucuzdur.** `sink` parametresi, `return`, koleksiyona eleman ekleme ve `Box`'a yerleştirme taşımadır: tamponun sahipliği el değiştirir, sayaç artmaz.

### 2. Sahiplik, taşıma ve kullanım sonrası durum

Her değerin tam bir sahibi vardır: bir değişken, bir struct alanı, bir koleksiyon elemanı ya da bir bölge. Sahip olmayan erişim yalnızca ödünçle olur.

- Bir değer `sink` parametresine, `return`'e ya da `Box::new`'e verildiğinde **taşınır**; eski değişken "taşındı" (moved) işaretlenir. Taşınmış bir değişkeni okumak `E0301` hatasıdır.
- Taşınmış değişkene yeniden değer atamak onu canlandırır (reinitialization); 0.1'de bu, `var` olarak tanımlanmış değişkenler için geçerlidir.
- Koşullu taşıma denetlenir: bir değişken yalnızca bir `if` dalında taşınırsa, sonrasında kullanımı ancak her iki dalda da yeniden atanmışsa geçerlidir.
- Kısmi taşıma (bir struct'ın yalnızca bir alanını taşımak) 0.1'de desteklenmez; 0.3'te alan bazlı taşıma değerlendirilecektir.

### 3. Ömür çıkarımı ve ödünç kuralları

Ömürler kullanıcı tarafından yazılmaz; `cantle-borrow` crate'i her fonksiyon için ödünç bölgelerini çıkarır. Temel kurallar:

1. **Bir ödünç, kaynağından uzun yaşayamaz.** Bir ödünç, kaynak değerin yok edilmesinden (drop) veya taşınmasından sonra kullanılamaz.
2. **`inout` dışlayıcıdır.** `inout` ödünç sürerken aynı değere başka bir okuma ya da yazma ödüncü verilemez; `&x` çağrısı süresince `x` başka yerde kullanılamaz.
3. **`let` paylaşımlıdır.** Aynı değere birden çok `let` ödünç aynı anda verilebilir; aralarında değiştirme yoktur.
4. **Ödünç saklanamaz.** `let` ve `inout` ödünçler bir değişkende, struct alanında, koleksiyonda ya da dönüş değerinde saklanamaz; yalnızca çağrı süresince yaşar. Bir değeri dışarı taşımak istiyorsan `sink`, kopya ya da `Shared<T>` kullanılır. (İstisna: bir `inout` parametresinin alanını ödünç döndüren erişimciler, 0.3'te projeksiyon kurallarıyla gelecektir.)
5. **Ödünç döndürme parametreye bağlanır.** Bir fonksiyon parametresinden türeyen bir ödünç döndürüyorsa derleyici bu bağı otomatik kurar; birden fazla aday varsa ve bağ belirsizse kod, bağı açıkça gösterecek biçimde (değer döndürmek, `sink` almak gibi) yeniden yazılmaya yönlendirilir. Ömür sözdizimi önerilmez.
6. **Kapsam sonu deterministiktir.** Değişkenler tanımlandıkları kapsamın sonunda, tanımlanma sırasının tersine yıkılır (drop). `return`, `?` ve `break` yollarında da hangi değerlerin yıkılacağı statik olarak bellidir.

Derleyici çıkarımda zorlanırsa **ömür sözdizimi yazdırmaz**; kodun yapısını değiştirmeyi önerir: değeri taşı (`sink`), kopyala (`clone()`), `Shared<T>` kullan veya bir `region`'a taşı. Bu, Rust'ın en çok şikâyet edilen "ömür cebri"ni hedef alır. Bunun her durumda mümkün olmadığı dürüstçe kabul edilir; 0.2'deki ergonomi çalışması bu iddianın ölçüleceği yerdir (Proje Planı Bölüm 18.3).

### 4. `Box<T>`

- `Box<T>`, `T`'yi heap'te tutan tekil sahipliktir. `Box::new(x)` tahsis eder ve `x`'i taşır; `Box` yıkıldığında içindeki `T` yıkılır, ardından bellek serbest bırakılır.
- Kullanım alanı: özyinelemeli türler (`Liste` örneği), büyük değerleri taşıma maliyetinden kurtarma ve `sink` ile sahiplik devri.
- `Box<T>` içeriğe `inout` erişim verir (`*b` veya `b.deger = ...`); `Box`'ı `inout` parametreye vermek kabın kendisini değiştirmez, içeriği değiştirir.
- `Box<T>` `Send`'dir (eğer `T: Send` ise) ve sahipliği aktarılabilir; `Shared<T>` değildir.
- Kaçış analizi, adresi alınmayan ve ödünç kaçmayan `Box`'ları stack'e indirebilir; bu bir optimizasyondur, gözlemlenebilir semantiği değiştirmez.

### 5. `Shared<T>` ve `Weak<T>`

- **Değişmezlik:** `Shared<T>` yalnızca `let` erişimi verir. İçindeki değeri değiştirmek için `Shared<Mutex<T>>` (çok iş parçacıklı) veya `Shared<Cell<T>>` (tek iş parçacıklı, 0.3) kullanılır. Bu kural, paylaşılan verinin veri yarışına girmesini tür düzeyinde engeller.
- **Sayaç:** Güçlü ve zayıf sayaçlar atomiktir; `clone()` bir atomik artırma, son güçlü referansın düşmesi bir atomik azaltma ve gerekirse serbest bırakmadır. Maliyet birkaç nanosaniyedir ve gizlenmez.
- **`new_cyclic`:** Düğümün kendi zayıf referansına kurulum sırasında erişmesi gereken döngüler için `Shared::new_cyclic(|zayif| ...)` verilir; kapanış yalnızca `Weak<T>` alır, güçlü referans oluşmadan önce döngü kurulabilir.
- **`Weak<T>`:** Sahiplik vermez. `upgrade()` güçlü referans hâlâ yaşıyorsa `Some(Shared<T>)`, aksi hâlde `None` döner. `Weak`'in kendisi `Drop` edilmez; bırakılması serbesttir.
- **Sızıntı:** `Weak` unutulursa döngü sızar; derleyici bunu yakalayamaz. Bu, referans sayımının bilinen bedelidir. `cantle lint` "döngü şüphesi" (`L0201`) uyarısı verir: bir `Shared<T>` alanı, aynı türden (doğrudan ya da dolaylı) yalnızca güçlü referanslarla erişilebilen bir döngü oluşturuyorsa uyarı çıkar.
- **`@noalloc` ile ilişkisi:** `Shared::clone` yeni heap tahsisi yapmaz ama atomik işlem yapar. `@noalloc` yalnızca heap tahsisini yasakladığı için `Shared::clone` kuralı ihlal etmez; ancak sıcak döngüde atomik maliyetin bilinçli olması gerekir ve `cantle lint` bunu `L0202` "sıcak yolda atomik sayım" notuyla bildirir. `Shared::new` ise tahsis yaptığı için `@noalloc` içinde yasaktır.

### 6. `Drop` ve kaynak sahipliği

- `Drop` arayüzü `fn drop(inout self)` metodunu tanımlar. Bir tür `Drop` uyguluyorsa alanları otomatik yıkılmazdan önce bu metot çağrılır; sonra alanlar sırayla yıkılır.
- `Drop` **deterministiktir**: değer hangi kapsamda ölürse orada çağrılır. Dosya, soket, kilit, FFI tutamacı gibi kaynaklar `Drop` ile güvenle kapatılır (RAII).
- `Drop` uygulayan bir tür kopyalanamaz (`Clone` türetilemez); taşınabilir. Bu, çift serbest bırakmayı engeller.
- `Drop::drop` içinde paniklemek tanımsız davranış değildir ama programı sonlandırır (panik sırasında ikinci bir panik); `cantle lint` bunu `L0203` ile uyarır.
- Taşıma sonrası eski değişken için `drop` çağrılmaz; sorumluluk yeni sahibine geçer.
- `Shared<T>` son güçlü referans düştüğünde `T`'yi yıkar; `Weak` tutamaçları `upgrade()` için `None` döner.

### 7. `@noalloc` doğrulaması

`@noalloc` bir efekt değil, derleyiciye kanıtlanan bir kısıttır. Anlamı: **bu fonksiyon ve çağırdığı her şey heap tahsisi yapamaz.**

Yasak olanlar: `Box::new`, `Shared::new`, `Shared::new_cyclic`, büyüyen `List`/`Map`/`String`/`StringBuilder` işlemleri, metin birleştirme, `region` tahsisi (`g.alloc`), kapanış kutusu gerektiren durumlar ve `@noalloc` olmayan bir fonksiyonu çağırmak.

İzin verilenler: `Array<T, N>` (sabit boyut, stack'te), `StringView`, dilimler, `let` ödünç yineleme, aritmetik, atomik işlemler (`Shared::clone`), panik (panik ayırma gerektirmez, süreç sonlanır).

```cnt
@noalloc
fn hatali() -> List<Int> {
    let l = [1, 2, 3]        // E0421
    l
}
```

Kurallar:

- Generik `@noalloc` fonksiyonlar **tüm somutlaşmalarında** tahsissiz olmalıdır; bir somutlaşma tahsis ediyorsa derleme hatası verir.
- `@noalloc`, `region` tahsisini de yasaklar (bölge de sonuçta heap'tir). Bölgeyi kuran fonksiyon `@noalloc` olamaz; ama bölge içindeki tahsissiz kod `@noalloc` olabilir.
- `@noalloc` fonksiyonlar panikleyebilir. Panik yasağı ayrı bir öznitelik (`@no_panic`) olarak 0.5'te gelecektir.
- `cantle run --stats` her `@noalloc` fonksiyon için derleme zamanı kanıtını ve çalışma zamanı tahsis sayısını raporlar.

### 8. `unsafe` ve ham işaretçiler

Ham işaretçiler (`*T`, `*mut T`), `transmute`, FFI çağrıları ve özel tahsis ediciler yalnızca `unsafe` bloğunda kullanılabilir. Her `unsafe` bloğu gerekçe yorumu ister ve lint bunu denetler. Güvenli alt küme tanımsız davranış (UB) içermez: taşma denetimi (debug), sınır denetimi, ömür denetimi ve çift serbest bırakma yoktur. `Cantle Miri` 0.3'te `unsafe` kodun UB'sini çalışma zamanında yakalamak için gelecektir.

### 9. Tanı kodları (bu RFC'den doğanlar)

| Kod | Anlam | Örnek mesaj |
|---|---|---|
| `E0301` | Taşınmış değerin kullanımı | "`b` taşındı; `tuket(b)` çağrısından sonra kullanılamaz" |
| `E0302` | Ödünç sürerken değiştirme | "`x` şu an `inout` ödünçte; burada okunamaz" |
| `E0310` | Kaçan ödünç | "`p` ödünç olarak döndürülemez; kapsamından daha uzun yaşıyor" |
| `E0311` | Ödüncün kaynağından uzun yaşaması | "`s` ödüncü, `nokta` yıkıldıktan sonra kullanılıyor" |
| `E0330` | `Clone` olmayan türün kopyalanması | "`Veritabani` kopyalanamaz; `clone()` yok" |
| `E0421` | `@noalloc` ihlali | "`@noalloc` fonksiyonu heap tahsisi yapamaz" |
| `L0201` | Döngü şüphesi | "`Shared<T>` alanları döngü kuruyor olabilir; `Weak<T>` düşünün" |
| `L0203` | `Drop` içinde panik | "`drop` panikleyebilir; süreç sonlanır" |

### 10. Rust, Hylo ve Swift ile karşılaştırma

| Konu | Rust | Hylo (eski Val) | Swift | Cantle |
|---|---|---|---|---|
| GC | Yok | Yok | Yok (ARC) | **Yok** |
| Varsayılan kopya | Derin kopya (açık `clone`) ya da taşıma | Değer semantiği; `inout` ile değiştirme | Değer türleri (struct/enum) kopya; sınıflar referans | Değer semantiği; koleksiyonlarda CoW ile O(1) kopya |
| Ömür yazımı | Her yerde açık (`'a`) | Yok (çıkarım) | Yok | **Yok (çıkarım); ömür sözdizimi yok** |
| Parametre modları | `&T`, `&mut T`, `T` (taşıma) | `let`, `inout`, `sink`, `yielded` | `let` sabit, `inout`, varsayılan kopya | **`let`, `inout`, `sink`** |
| Paylaşılan sahiplik | `Rc<T>`/`Arc<T>` + `RefCell`/`Mutex`; değiştirilebilirlik içte | Zayıf; döngü desteği yok | ARC; sınıflar referans; `weak` | `Shared<T>` (değişmez) + `Weak<T>`; değişiklik `Mutex`/`Cell` ile açık |
| Döngüsel grafikler | `Rc`/`Arc` + `Weak`, ya da arena + indeks | Zayıf | ARC + `weak`; sızıntı mümkün | `Shared`/`Weak`; 0.2'de `region`/`Arena` + `Id<T>` |
| Deterministik yıkım | Evet (`Drop`) | Evet (`deinit`) | ARC ile çoğunlukla, ama gizli kopyalar geciktirir | **Evet, `Drop` kapsam sonunda** |
| Tahsis denetimi | Yok (elle) | Yok | Yok | **`@noalloc` derleyici kanıtı** |
| Gizli referans sayımı | Yok | Yok | **Var** (her kopyada atomik/atomik olmayan sayaç) | Yok; paylaşım `Shared<T>` ile açık |

Farkın özü: Swift'in ARC'si referans sayımını **gizli** yapar, döngüleri çözmez ve kopya maliyetini koda saklar. Rust ise güvenliği her satıra yayar. Cantle, Hylo'nun değer semantiği ve parametre modlarını temel alır; üzerine Rust'ın `Weak`/arena araçlarını, Swift'in dil–kütüphane bütünlüğü dersini ve kendi `@noalloc` kanıtını ekler. Bu bir araştırma iddiası değil, bilinen fikirlerin ürünleşmiş birleşimidir.

## Dezavantajlar

- **Döngüsel grafiklerde tasarım disiplini gerekir.** `Weak` unutulursa sızıntı olur; arena + `Id` ise düğüm yaşamını elle yönetmeyi gerektirir. GC'li bir dilde bu görünmezdir.
- **Paylaşılan değiştirilebilir durum zahmetlidir.** `Mutex<T>`/`Cell<T>`/aktör gerektirir; `Rc<RefCell<T>>` alışkanlığı doğrudan taşınmaz.
- **Ödünç denetimi sınırlarda hâlâ vardır.** `inout`, `sink`, ödünç saklayan kaplar ve `region` sınırlarında kod bazen yeniden yazılır. "Rust'ın yazım yükünü azaltma" iddiası 0.2 ergonomi çalışmasıyla kanıtlanmalıdır; kazanç %30'un altında kalırsa tasarım sadeleştirilir.
- **`Shared<T>` atomik maliyeti ve bellek başlığı taşır.** Her `clone` bir atomik işlemdir; tek iş parçacıklı kodda bile bu bedel ödenir.
- **CoW sayacı tek iş parçacıklıdır.** Bu değerler doğrudan iş parçacıkları arasında paylaşılamaz; `Send`/`Sync` sınırında ek sarmalayıcı gerekir.
- **Öğrenme eğrisi Rust'tan düşük, Java/Python'dan yüksektir.** Değer/ödünç/taşıma ayrımı yeni başlayan için kavramsal bir yüktür.
- **`@noalloc` doğrulaması derleme süresini ve derleyici karmaşıklığını artırır.** Her çağrı grafiği için tahsis özeti hesaplanır; generiklerde tüm somutlaşmalar denetlenir.
- **Geriye dönük uyumluluk:** 0.1'de dil zaten kararlı değildir; 1.0'dan sonra bu modeldeki değişiklikler yalnızca edition ile yapılabilir.

## Alternatifler

1. **İzlemeli çöp toplayıcı (tracing GC).** Java/Go/Dart/JS modeli. Duraklama, bellek fazlalığı (1,5–3x), yazma bariyeri, yığın taraması ve çalışma zamanı boyutu getirir; oyun kare bütçesi, ses, robotik ve wasm/GPU hedefleriyle çelişir. Ayrıca sıcak döngüde GC safet noktaları vektörleştirmeyi engelleyebilir. Reddedildi.
2. **İsteğe bağlı GC (hibrit model).** Dilin tür sistemini ve ABI'sini ikiye böler; "GC'siz" iddiasını pazarlama sözüne indirger; kütüphaneler hangi tarafta olduğunu belirtmek zorunda kalır. Reddedildi. (Kütüphane düzeyinde bir `Gc<T>` paketi 1.x'te topluluk tarafından yazılabilir; çekirdekte yoktur.)
3. **ARC (Swift modeli).** Referans sayımını gizler, döngüleri çözmez, kopya maliyetini görünmez kılar ve atomikliği dilin kararına bırakır. Cantle'nin "maliyet görünürdür" ilkesiyle çelişir. Paylaşım açıkça `Shared<T>` ile istenir. Reddedildi.
4. **Rust'ın modelini olduğu gibi almak (her yerde ömür ve ödünç).** Kanıtlanmış ve güvenlidir; ama Cantle'nin varlık nedeni olan "daha az yazım yükü" iddiasını baştan çürütür. Rust, derleyicimizin dili olarak kalır; kullanıcı dili değil. Reddedildi.
5. **Yalnızca bölge (region) tabanlı bellek yönetimi.** Çok hızlı ve basittir; ama uzun ömürlü, paylaşılan ve döngüsel veri yapılarında (UI ağacı dışındaki her şey) kullanışsızdır. Bölge, `Shared`/`Weak`'in yerine değil yanına konumlanır. Tek başına reddedildi.
6. **Pony'nin referans yetenekleri (reference capabilities).** Veri yarışsızlığını kanıtlar; ancak yetenek sisteminin karmaşıklığı benimsenmeyi öldürdü ve Pony hâlâ GC kullanıyor. Cantle üç kavram öğretir: kopyala, devret, paylaş. Reddedildi.
7. **Vale'nin generational references'ı.** Güvenli ve ilginçtir; ama araştırma aşamasında kaldı ve ürünleşmedi. Cantle bu fikri yalnızca `Id<T>` tutamacında, kütüphane düzeyinde ve sade biçimde kullanır. Tam sistem olarak reddedildi.
8. **Güvenliksiz C/C++ modeli.** Hızlıdır ama bellek güvenliği yoktur; Cantle'nin "güvenli varsayılan" ilkesiyle doğrudan çelişir. Reddedildi.

## Geçiş planı

- **0.1 (Kıvılcım):** Değer semantiği + CoW, `let`/`inout`/`sink`, çıkarılan ömürler, `Box<T>`, `Shared<T>`/`Weak<T>`, `Drop`, `@noalloc`, `unsafe` blokları. `region` ve `Shared<Cell<T>>` yoktur.
- **0.2:** `region`/`Arena<T>` + `Id<T>`; ergonomi çalışması (10 program, Rust ile karşılaştırma); sonuçlara göre `region` sözdizimi revize edilebilir.
- **0.3:** `Shared<Cell<T>>`, `inout` alan ödünçleri (projeksiyonlar), alan bazlı kısmi taşıma, `Cantle Miri`.
- **0.5:** `no_std` benzeri gömülü mod; `@no_panic`.
- **1.0 sonrası:** Bu modeldeki kırıcı değişiklikler yalnızca edition ile. Kütüphane düzeyinde `Gc<T>` topluluk paketi olarak mümkündür; çekirdeğe girmez.

Mevcut kod yoktur; bu RFC yeni bir dil için tasarım kararıdır. Plan Bölüm 6'daki örnekler bu RFC'nin kılavuz düzeyindeki örnekleriyle birebir uyumludur.
