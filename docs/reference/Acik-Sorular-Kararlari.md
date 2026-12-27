# Cantle Dil Referansı — Açık Soruların Kararları (S-01…S-42)

Bu dosya, [Cantle Dil Referansı](Cantle-Dil-Referansi.md) 18.2 bölümündeki 42 açık sorunun (`S-01…S-42`) karara bağlanmış hâlini tek tabloda toplar. Kararlar, proje sahibinin 27 Aralık 2026'da verdiği yetkiyle ("Hangisini daha iyi olarak kabul ediyorsan artık öyle devam et") alınmıştır ve [ADR 0007](../../decisions/0007-acik-sorular-ve-kararlar.md) ile birlikte okunur.

**Durum: taslak.** Kararlar, 0.1 derleyicisi ve RFC süreciyle sınanana kadar bağlayıcı değildir. Referansın 18.2 tablosu bu değişiklikte düzenlenmemiştir; 18.1'in kuralı gereği sorular bir sonraki dokümantasyon turunda 18.2'den çıkarılıp 18.3 karar günlüğüne yazılacak ve ilgili taslak kararlar (`T-xx`) güncellenecektir. O güncellemeye kadar karar kaydı burasıdır.

Kural olarak referansın kendi **öneri** sütununda belirtilen seçenek alınmıştır. Öneri bir erteleme ise ("0.2'de karar", "0.1'de kapalı") erteleme aynen kaydedilmiş, öneri bir koşul taşıyorsa koşul korunmuştur. Öneri sütununda seçenek adı verilmemiş yerlerde planın ilkelerine (GC yok, maliyet görünür, sürpriz yok, küçük çekirdek) en yakın ve 0.1 taslağıyla çelişmeyen seçenek seçilmiştir.

| Sütun | Anlamı |
|---|---|
| **No** | Sorunun referanstaki kimliği (`S-xx`). |
| **Konu** | Referans 18.2'deki konu başlığı. |
| **Karar** | Seçilen seçenek ve kısa sonucu. |
| **Gerekçe** | Seçimin nedeni (kısa). |
| **Durum** | `0.1`: karar 0.1'de yürürlükte. `0.2+`: konu ileri bir sürüme ait (0.2, 0.3); karar o sürümde bağlayıcı olur, 0.1'de özellik yoktur ya da "bu sürümde desteklenmiyor" tanısı verilir. `izlemede`: 0.1'de bir kural yürürlükte, ancak belirli bir sürümde yeniden değerlendirilmesi kararlaştırıldı. |

## Karar tablosu

| No | Konu | Karar | Gerekçe | Durum |
|---|---|---|---|---|
| S-01 | `loop` ve etiketli döngüler 0.1'de kalıcı mı? | Kalır: `loop` ve etiketli döngüler (`'etiket: while ... { break 'etiket }`) 0.1'dedir (T-12). | `break` değer taşımadığı için `loop` yalnızca "sonsuz döngü" adıdır; etiketli `break` iç içe döngülerde çıkışı okunur kılar, ikisi de zararsızdır. | 0.1 |
| S-02 | `borrow self` alıcısı | 0.1'de `borrow self` ≡ `self` (T-31); ayrıca `inout self` vardır. Ayrım gerekirse UI (0.5) sürümünde (c) seçeneği değerlendirilir. | Değer semantiğinde `self` zaten salt-okunur ödünçtür; ayrı yazım 0.1'de anlam farkı yaratmaz. Arayüz ağacında ince ödünç ayrımı gerekebilir. | izlemede |
| S-03 | Yapı oluşturma: `{ }` mü `( )` mü tek biçim? | 0.1'de iki biçim de geçerli (T-53); `( )` biçiminin 1.0'da kaldırılması değerlendirilecek. | `{ }` alan adlarıyla okunur ve varsayılan biçimdir; `( )` kısa yapılar için pratiktir. İkisini 0.1'de kabul etmek geçişi kolaylaştırır. | izlemede |
| S-04 | Tür düzeyi ilişkili öğelerde ayırıcı: `::` mi `.` mi? | `::` (T-38): `Shared::new(...)`, `Nokta::yeni(...)`. Plandaki `Shared.new` yazımları 0.1 öncesi güncellenir. | `.` değer üzerindeki alan/metot erişimine, `::` tür düzeyine ayrılır; hangisinin tür hangisinin değer olduğu tek bakışta anlaşılır. | 0.1 |
| S-05 | Dönüş türünde `let T` yazımı | Kalır (T-05): ödünç döndüren fonksiyon `-> let T` yazar; ödünç döndürmenin tek yolu budur. | Değer semantiğinde ödünç dönüş ayrı bir yazım ister; `&T` benzeri ikinci bir ödünç sözdizimi tür sistemini ikiye bölerdi. | 0.1 |
| S-06 | Dönüş türü çıkarımı | Çıkarılmaz (T-24): yazılmazsa `()` kabul edilir; fonksiyon imzaları açıktır. | Plan §5.2 "fonksiyon imzaları açık" ilkesi: hızlı derleme, okunur API, iyi hata mesajı. Çıkarım sonraki sürümlerde ayrı RFC ile değerlendirilebilir. | izlemede |
| S-07 | Varsayılan parametre / geç başlatma | Yok (0.1): varsayılan parametre de "önce `let x: T`, sonra tek atama" da yoktur. | `if` ifadesi ve `Nokta::yeni` gibi kurucular ihtiyacı karşılar; varsayılan parametre aşırı yükleme (6.10) ve adlandırılmış argümanlarla çakışan ek kural yığını getirir. | 0.1 |
| S-08 | `region.alloc` dönüş türü ve bölge tutamacı | 0.1'de kapalı (`region` 0.2, "bu sürümde desteklenmiyor" tanısı); nihai tutamak tasarımı 0.2'de kararlaştırılır. Eğilim (a): `Arena<T>` tutamacı, öğelere `Id<T>` ile erişim. | Bölge API'si `region` sözdizimiyle birlikte tasarlanmalı; `region` 0.1 kapsamında yok (ADR 0006). Referansın 12.14'teki taslağı (a) yönündedir. | 0.2+ |
| S-09 | `as` dönüşüm işleci | Yok. Dönüşümler açık `to_*` / `try_to_*` metotlarıyla (T-17, T-43); işaretçi dönüşümü `transmute` ile (unsafe). | Dönüşümün kayıp verip vermediği adda görünür olur (`to_*` doygun, `try_to_*` `Option` döner); `as` sessiz daraltmayı gizlerdi. | 0.1 |
| S-10 | Tamsayı tasarımı: varsayılan `Int` (i64), kısa adlar, taşma, `isize`/`usize` | T-07/T-14/T-61: varsayılan `Int` (i64), kısa adlar (`u8`, `i64`) takma ad, taşma her kipte panikler; `isize`/`usize` yoktur. `S-36` bu karara birleştirildi. | Platformdan bağımsız boyut ve sessiz sarmalama yerine panik: "hata görünür olsun". `isize`/`usize` platforma bağlı davranışı geri getirirdi. | 0.1 |
| S-11 | `pub(crate)`, `pub(super)` görünürlükleri | Yok (0.1): yalnızca `pub` ve modüle özgü (özel) görünürlük vardır. | 0.1'in modül ağacı sığdır; çok modüllü kütüphanelerde `pub(paket)` ileride eklenebilir. | izlemede |
| S-12 | `use` gruplama ve yeniden adlandırma | `use yol.ogesi as Ad` vardır; `use a.{b, c}` gruplaması 0.1'de yoktur. | Gruplama dilbilgisine ve biçimlendiriciye ek kural getirir; 0.1'de tek öğeli `use` satırları yeterlidir. Gruplama 0.2'de değerlendirilir. | izlemede |
| S-13 | Takma ad kapsamı ve `where` cümleleri | Tür takma adı modül kapsamlıdır; `where` cümlesi 0.1'de yoktur, kısıtlar `<T: A + B>` biçiminde yazılır. | `where` asıl olarak ilişkili türlerle (0.3) anlam kazanır; 0.1'de kısıt listesi parametre başlığında okunur. | izlemede |
| S-14 | Demet yapıları (`struct Nokta(Float, Float)`) | Yok (0.1): demet yapısı da tek alanlı sarmalayıcı da normal yapıyla yazılır (`struct Kimlik { deger: Int }`). | Demet yapısı adsız alan erişimi (`.0`) ve ek desen kuralları getirir; FFI sarmalayıcıları normal yapıyla yazılır (15.6). | 0.1 |
| S-15 | Desen türleri: `\|` veya, aralık, `@`, dilim, `&` | 0.1'de `\|`, tamsayı/karakter aralığı ve `@` vardır; dilim deseni ve `&` deseni yoktur (`&` deseni T-58 uyarınca 0.2'de). | Bu küme `match`'in günlük ihtiyacını karşılar; dilim ve `&` desenleri ödünç desenleriyle birlikte gelir. | 0.1 |
| S-16 | `for` yinelemesinde bağlama modu (`for (p, v) in ...`, `query(inout Position, let Velocity)`) | `for x in liste` listeyi ödünçler, `x` salt-okunur ödünçtür; değiştirmek için `iter_mut()` kullanılır (T-47). `for inout x` ve ECS'ye özel `query(inout ...)` 0.1'de yoktur. | Tek bir yineleme kuralı öğrenmesi kolaydır; ECS `query` sözdizimi oyun fazında (0.6) ayrıca değerlendirilir. | izlemede |
| S-17 | Adlandırılmış argümanların sırası | Parametre sırasında (T-35): adlandırılmış argümanlar atlanabilir, yerleri değiştirilemez. | Çağrıyı okumayı ve hata mesajını basit tutar; aşırı yükleme olmayan dilde serbest sıra gereksiz karmaşıklıktır. | 0.1 |
| S-18 | Kapanış yakalama: ödünç mü taşıma mı? `move` gerekir mi? | Varsayılan ödünç yakalama (T-36); `move` anahtar sözcüğü ve açık yakalama listesi 0.1'de yoktur. | Değer semantiğinde kapanış, kapsamındaki değişkenleri ödünçler; sahiplik taşıma ihtiyacı async/aktörlerle (0.3) belirginleşir. | izlemede |
| S-19 | Operatör aşırı yükleme | Yok (0.1); sayısal türler dışında işlemler adlı metotlardır. | Aşırı yükleme olmayan dilde operatörün anlamı sabit kalır; `+`'nın gizli tahsis yapması "maliyet görünürdür" ilkesiyle çelişir. | 0.1 |
| S-20 | Satır içi modüller (`mod ad { ... }`) | Vardır: dosya modülüyle aynı yol ve görünürlük kurallarına tabidir. | Dilbilgisi zaten destekler; testleri ve küçük yardımcı modülleri tek dosyada tutmayı sağlar. | 0.1 |
| S-21 | `const fn` ve ilişkili sabitler | Yok (0.1): `const fn` ve `impl` içinde `const` yoktur (T-54); sabitler modül düzeyindedir. | Sabit değerlendirme 0.1'de sabit ifadelerle sınırlıdır; `const fn` 0.2'de değerlendirilir. | izlemede |
| S-22 | `main` `Result` döndürebilir mi? | Hayır (0.1): `main` parametresizdir ve `()` döndürür; hatalar `main` içinde ele alınır ya da `panic` edilir. | `main`'in hata yolu çalışma zamanının hata biçimlendirmesine bağlıdır; `Result` dönen `main` 0.2'de değerlendirilir. | izlemede |
| S-23 | Global durum / `static` | Yok (0.1): yalnızca `const` vardır, değiştirilebilir global durum yoktur. | Gizli global durum "sürpriz yok" ilkesiyle çelişir; `static Mutex<T>` eşzamanlılıkla (0.3) gelir. | izlemede |
| S-24 | `any` sınırları [0.2] | 0.2'de yalnızca `any Arayüz` biçimi; çıplak `any` ve `any A + B` yoktur. Çok arayüzlü `any` 0.3'te değerlendirilir. | Tek arayüzlü `any` dinamik dağıtımın asgari hâlidir; tür kümesi birleşimi tür sistemini genişletir. | 0.2+ |
| S-25 | `Weak<T>` `Send`/`Sync` mi? [0.3] | `Weak<T>`, `Shared<T>` gibi `T: Send + Sync` koşuluyla `Send`/`Sync` olur. | `Weak::upgrade` aynı atomik sayacı paylaşır; `Shared<T>` için geçerli olan güvenlik gerekçesi `Weak` için de aynen geçerlidir. | 0.2+ |
| S-26 | Yıkım sırası ayrıntıları (geçiciler, alanlar, kapanışlar) | Yerel değişkenler tanım sıralarının tersine, aynı ifadedeki geçiciler oluşturulma sıralarının tersine yıkılır. | Ters sıra, bağımlılığı (önce türetilen, sonra kaynak) doğal karşılar; Rust ve C++ alışkanlığıyla uyumludur. | 0.1 |
| S-27 | Panik davranışı: unwind mi abort mu? | Varsayılan abort: panik süreci durdurur (T-29 ile tutarlı). `--unwind` 0.3'te değerlendirilir. | Çözülme (unwind), her kapsamda `Drop` çalıştırmayı ve tablo tabanlı veri eklemeyi gerektirir; 0.1'in küçük çalışma zamanı ve tek iş parçacığı hedefiyle abort uyumludur. | 0.1 |
| S-28 | `extern` ayrıntıları: fonksiyon işaretçileri, `@repr(c)` enum, ABI adları, yapı döndürme | 0.1 taslağındaki küme: `extern "c"` blokları, `extern "c" fn(...)` işaretçileri, `@repr(c)` enum, 16 bayta kadar yapı döndürme. | C ABI'sinin günlük kullanımı (SQLite, SDL3, HarfBuzz) bu kümeyle karşılanır; daha geniş ABI desteği 0.2'ye kalır. | 0.1 |
| S-29 | `?` dönüşümü `From` üzerinden mi? | Evet: `?`, `Err(e)`'yi kapsayan fonksiyonun hata türüne `From` ile dönüştürür (plan §15.2). `From` 0.1'de `?` için bulunur. | Plan hata arayüzünü `Error` + `From` dönüşümleriyle tanımlar; aynı tür zorunluluğu kütüphane sınırlarında hata türlerini birbirine kilitler. | 0.1 |
| S-30 | Dizi tekrar değişmezi `[x; N]` | 0.1'de vardır; `N` sabit olmalı ve `x` kopyalanabilir (`Clone`) olmalıdır. | 64 öğeli sıfır dizisi gibi sabit tablolar için pratiktir; `N` sabit ve `x` kopyalanabilir koşulu tekrarı derleme zamanında maliyetsiz kılar. | 0.1 |
| S-31 | Metin türleri ayrıntıları: `String`/`StringBuilder`/`StringView`, `print` prelude'da mı? | `print` prelude'da değildir; `use std.io.print` gerekir. Üç metin türünün rolleri 4.5'teki gibidir. | Prelude yalnızca dilin çekirdek türlerini ve standart arayüzleri taşır; G/Ç platforma bağlıdır ve açıkça içe aktarılmalıdır. | 0.1 |
| S-32 | `match` kollarında virgül | Bloklu kollarda virgül isteğe bağlıdır (T-49); bloksuz kollarda zorunludur. | Blok zaten kolun sonunu belirler; virgül zorunluluğu gereksiz gürültü olur. | 0.1 |
| S-33 | `Id<T>` geçersizleşmesi [0.2] | Jenerasyon artışı: silinen düğümün jenerasyonu artar, eski `Id` ile erişim `None` döner. | `Option` dönüşü silinmiş düğüme erişimi UB olmaktan çıkarır; GC'siz arena modelinde ek maliyet bir karşılaştırmadır. | 0.2+ |
| S-34 | Türlerde `@must_use` | 0.1'de yok: `@must_use` yalnızca açıkça işaretli fonksiyonlarda geçerlidir; `Result`/`Option` otomatik `@must_use` değildir. Türlerde uygulanması 0.2'de değerlendirilir. | 0.1'de uyarı yükünü düşük tutmak; tür düzeyi `@must_use`, `Option`/`Result` dönen her ifadeyi uyarıya boğabilir. | izlemede |
| S-35 | `test`/`bench` için ayrı giriş noktası | Gerekmez: `cantle test` ve `cantle bench` kendi giriş noktasını üretir; `test`/`bench` blokları dosya içinde durur. | Kullanıcıya ek bir giriş noktası yazdırmamak test yazmayı kolaylaştırır; test çerçevesi giriş noktasını ve raporlamayı sahiplenir. | 0.1 |
| S-36 | — (S-10'a birleştirildi) | Ayrı soru değil; karar S-10'da verildi (tamsayı tasarımı). | Referansta bu satır `S-10`'a birleştirilmiş boş bir satırdır; kendi başına seçenek içermez. | 0.1 |
| S-37 | `inout` parametrenin kapsamı ve kaçamaması; ödünç saklayan kullanıcı türleri | `inout` ödünç parametre kapsamı dışına kaçamaz ve saklanamaz; `StringView` dışında ödünç alan kullanıcı türü yazılamaz. `inout` projeksiyonu 0.3'te değerlendirilir. | Ödünç saklayan türler ömür yazımını geri getirir; 0.1'de ödünçler yalnızca çağrı süresince yaşar. | izlemede |
| S-38 | İndeksleme kopya mı ödünç mü? `push` taşır mı? | `l[i]` kopyalar (`T: Clone` ise), `push(sink)` değeri taşır. | Değer semantiğiyle tutarlıdır: indeksleme bir değer üretir, `push` sahipliği listeye devreder. Ödünç isteyen `get(i)` ve `iter()` kullanır. | 0.1 |
| S-39 | Arayüz varsayılan metotlarının görünürlüğü | Arayüz metotları `pub`'dır; ayrıca `pub` yazılmaz. | Arayüz sözleşmesi zaten açık API'dir; görünürlüğü tekrar yazmak gürültü olur. | 0.1 |
| S-40 | `assert` ile `expect` ayrımı; `assert_eq` benzeri yardımcılar | `assert` her kipte denetler; `expect` yalnızca test/bench bağlamında çalışır ve başarısızlığı test raporuna yazar. `assert_eq` benzeri yardımcılar 0.1'de yoktur. | `assert` üretimdeki değişmezleri korur (ihlal paniktir), `expect` test diline ait bir deyimdir. | 0.1 |
| S-41 | Biçim belirteci ayrıntıları (`{:?}`, iç içe genişlik, adlandırılmış argüman) | T-44'teki biçim: `[[dolgu]hizalama][isaret][#][0][genislik][.hassasiyet][tur]`; `{:?}` yok, iç içe genişlik yok; adlandırılmış argümanlar `{ad}` enterpolasyonuyla verilir. | Biçim belirteci değişmez olmalıdır; `{:?}` (Show) 0.1'de kullanımdan kaldırıldı (T-45), iç içe genişlik çalışma zamanı biçimlendirmesi gerektirir. | 0.1 |
| S-42 | Standart arayüz metot adları ve imzaları (`eq`, `cmp`, `hash`, `show`, `format`, `clone`, `default`, `from`, `message`, `drop`) | Bu belgedeki adlar (Taslak): `eq`, `cmp`, `hash`, `show`, `format`, `clone`, `default`, `from`, `message`, `drop`. | Kısa, tek sözcüklü ve tutarlı bir kümedir; plan §7.2 ve §15.2 arayüz adlarını verir, metot adlarını vermez. 0.1 derleyicisi bu imzaları uygular. | 0.1 |

**Dağılım:** 42 sorunun 25'i `0.1`, 4'ü `0.2+`, 13'ü `izlemede` olarak işaretlendi.

## 0.2 ve sonrasına ertelenenler

Bu dört soru, konusu ileri bir sürüme ait bir özellik olduğu için 0.1'de kapatılmadı; karar o sürümde bağlayıcı olur ve 0.1 derleyicisi ilgili sözdizimine "bu sürümde desteklenmiyor" tanısı verir (referans §16.5).

| No | Ertelenen sürüm | Ne bekleniyor |
|---|---|---|
| S-08 | 0.2 (`region`) | `region.alloc` dönüş türü ve bölge tutamacı: eğilim `Arena<T>` tutamacı + `Id<T>`; nihai tasarım 0.2'de verilecek. |
| S-24 | 0.2 (`any`) | `any` sınırları: 0.2'de yalnızca `any Arayüz`; çok arayüzlü `any A + B` 0.3'te değerlendirilecek. |
| S-25 | 0.3 (`async`/eşzamanlılık) | `Weak<T>` `Send`/`Sync`: `Shared<T>` ile aynı koşul (`T: Send + Sync`). |
| S-33 | 0.2 (`region`) | `Id<T>` geçersizleşmesi: jenerasyon artışı, eski `Id` `None` döner. |

## Sonradan yeniden bakılması önerilenler

Aşağıdaki beş soruda 0.1 için net bir kural var, ama kararın geri dönüşü en pahalı olabilecek olanlar bunlar; ilgili sürümde ölçümle yeniden bakılması önerilir.

- **S-02 (`borrow self`):** UI (0.5) arayüz ağacında ince ödünç ayrımı gerekip gerekmediği ölçülmeli. Gerekirse `self` = `borrow self`, ayrıca `inout self` biçimine geçilir; bu, 0.5 öncesi yapılması gereken bir dil değişikliğidir (RFC ister).
- **S-03 (yapı oluşturma biçimi):** 1.0'a kadar iki biçim birlikte yaşayacak; `( )` biçiminin kullanım oranı ölçülüp kaldırılması değerlendirilmeli. Kaldırma kararı 1.0 edition'ına kadar verilmelidir.
- **S-16 (`for` bağlama modu):** Oyun fazında (0.6) ECS'nin `query(inout Position, let Velocity)` ihtiyacı `iter_mut()` ile karşılanamazsa ECS'ye özel sözdizimi gündeme gelir; dilin geneline yayılmadan önce 0.6'da sınanmalı.
- **S-18 (kapanış yakalama):** 0.3'te async ve aktörlerle birlikte `move` ihtiyacı doğabilir; görevlere taşınan kapanışlar için sahiplik aktarımı gerekiyorsa `move` anahtar sözcüğü bu sürümde değerlendirilmeli.
- **S-34 (türlerde `@must_use`):** 0.2'de `Result`/`Option` için otomatik `@must_use` ölçülmeli; uyarı yükü kabul edilebilir düzeyde kalırsa tür düzeyi `@must_use` eklenir.

## Taslak kararlar (T-01…T-61) ne olur?

Referansın 18.3'teki `T-xx` kayıtları, planın sessiz kaldığı sözdizimi ve semantik ayrıntılardır ve 0.1 derleyicisi için zaten yürürlüktedir. Yukarıdaki S kararları, bir kısmını açıkça onaylar; kalanlar taslak karar olarak olduğu gibi kalır ve bu kararlarla çelişmez.

| S kararı | Onayladığı taslak kararlar |
|---|---|
| S-01 | T-12 (`loop` ve etiket) |
| S-02 | T-31 (`borrow self` ≡ `self`) |
| S-03 | T-53 (iki yapı değişmezi biçimi) |
| S-04 | T-38 (`::` / `.` ayrımı) |
| S-05 | T-05 (`let T` dönüşü) |
| S-06 | T-24 (dönüş türü çıkarılmaz) |
| S-09 | T-17 (`try_to_*`), T-43 (`to_*` doygun) |
| S-10 | T-07 (varsayılan `Int`), T-14 (kısa tamsayı adları), T-61 (taşma panikler) |
| S-15 | T-58 (`&` deseni 0.2) |
| S-16 | T-47 (`inout` yineleyici) |
| S-17 | T-35 (adlandırılmış argüman sırası) |
| S-18 | T-36 (kapanış ödünç yakalar) |
| S-21 | T-54 (ilişkili sabit yok) |
| S-27 | T-29 (`drop`'ta panik → abort) |
| S-32 | T-49 (bloklu kolda virgül isteğe bağlı) |
| S-41 | T-44 (biçim belirteci); T-45 kullanımdan kaldırıldı |
| S-42 | Bu belgedeki standart arayüz imzaları (taslak) |

Bu tablonun dışında kalan `T-xx` kayıtları (T-01…T-04, T-06, T-08…T-11, T-13, T-15, T-16, T-18…T-20, T-22, T-23, T-25…T-28, T-30, T-32…T-34, T-37, T-39…T-42, T-46, T-48, T-50…T-52, T-55…T-57, T-59, T-60) referansın taslak kararları olarak yürürlükte kalır. `T-21` T-13 ile aynıdır; `T-45` kullanımdan kaldırılmıştır.

## Referans metninde düzeltilmesi gereken taslak satırlar

Üç yerde referansın gövde metni, 18.2'deki öneriyle ve bu kararlarla çelişiyor. Referans bu değişiklikte düzenlenmediği için düzeltmeler bir sonraki dokümantasyon turuna bırakıldı; 0.1 derleyicisi bu kararları esas alır.

| Kayıt | Referanstaki taslak satır | Kararla uyumlu hâli |
|---|---|---|
| S-27 | §11.8: "Varsayılan panik davranışı 0.1 taslağında çözülerek (unwind) sonlanmadır; `cantle build --panic=abort` ile doğrudan sonlandırma seçilebilir." | Varsayılan **abort**'tur; panik süreci durdurur. `--unwind` seçeneği 0.3'te değerlendirilir. |
| S-30 | §4.8: "`[0; 64]` tekrar biçimi 0.1 taslağında yoktur; `Array::filled(0)` kullanılır." | `[x; N]` 0.1'de vardır; `N` sabit, `x` kopyalanabilir/`Clone` olmalıdır. `Array::filled(0)` yine kullanılabilir. |
| S-29 | §7.9: "`From` arayüzü ve `x.into()` dönüşümü 0.1'de yoktur." | `From` 0.1'de `?` dönüşümü için vardır (plan §15.2, referans §11.3). `x.into()` kısayolu 0.1'de gerekmez; kullanıcı türleri için `to_*` metotları önerilir. |

Bunlara ek olarak `S-04` kararı planın örneklerindeki `Shared.new(...)`, `World.new()`, `App.new(...)` yazımlarının 0.1 öncesinde `Shared::new(...)` biçimine güncellenmesini gerektirir (referans Ek B.2'de aynı sapma kayıtlıdır).
