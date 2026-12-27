# ADR 0002: Çöp Toplayıcı Olmaması

- **Durum:** Kabul edildi (kesinleşti)
- **Tarih:** 27 Aralık 2026
- **İlgili:** RFC 0001 (bellek modeli), RFC 0002 (parametre modları), Proje Planı Bölüm 4, 6, 25 (karar 4 ve 13)

## Bağlam

Cantle'nin hedeflediği alanlar — oyun kare bütçesi (16,6 ms / 8,3 ms), ses, robotik kontrol, düşük gecikmeli sunucu, wasm/edge, gömülü ve GPU çekirdekleri, cihaz üstü yapay zeka çıkarımı — çalışma zamanı duraklamalarını ve öngörülemez bellek tepe noktalarını affetmez. Çöp toplayıcı (GC) şu bedelleri getirir: duraklama (stop-the-world ya da p99 kuyruğu), 1,5–3x bellek fazlalığı, yazma bariyeri/yığın taraması maliyeti, büyük çalışma zamanı ve sıcak döngüde GC safet noktalarının optimizasyonları engellemesi.

Öte yandan GC'siz güvenlik, Rust'ın on yılda kanıtladığı gibi mümkündür; ama Rust'ın bir bedeli vardır: her yerde ömür yazmak, ödünç denetleyicisiyle mücadele, `Rc<RefCell<T>>` kaçışları. Hylo değer semantiği ve parametre modlarıyla bu yükü azalttığını gösterdi; ama döngüsel grafik desteği zayıf kaldı.

Cantle'nin sorusu şuydu: GC olmadan güvenli, öngörülebilir ve Rust'tan daha az yazım yükü isteyen bir bellek modeli kurulabilir mi?

## Karar

**Cantle'de çöp toplayıcı yoktur.** Bu, sonradan kapatılabilen bir özellik değil, dilin temelidir. Bellek şu araçlarla yönetilir:

- **Değer semantiği varsayılan:** `struct`, `enum`, `List`, `Map`, `Set`, `String` değer türüdür; atama kopyadır, koleksiyonlarda copy-on-write (CoW) ile O(1)'dir; kapsam sonunda deterministik `Drop` çalışır.
- **Parametre modları:** `let` (salt-okunur ödünç, varsayılan), `inout` (dışlayıcı değiştirilebilir ödünç, çağrıda `&x`), `sink` (sahiplik devri). Günlük kodda ömür (lifetime) yazılmaz; ömürler derleyici tarafından çıkarılır ve kaçan ödünç derleme hatasıdır.
- **`Box<T>`:** özyinelemeli türler ve büyük değerler için tekil heap sahipliği.
- **`Shared<T>` / `Weak<T>`:** paylaşılan, değişmez referans sayımlı sahiplik; döngüyü `Weak` kırar. Atomik sayaç maliyeti açıktır; sızıntı riski `Weak` unutulursa vardır ve lint ile uyarılır.
- **`region` / `Arena<T>` + `Id<T>` (0.2):** toplu tahsis, tek hamlede serbest bırakma, döngüye izin; jenerasyonlu tutamaçlar silinmiş düğüme erişimi `Option` ile güvenli kılar. Cantle UI ağacı ve oyun ECS'si buna dayanır.
- **`@noalloc`:** bir fonksiyonun (ve çağırdıklarının) heap tahsisi yapamayacağını derleyiciye kanıtlatır; sıcak yollar ve GPU çekirdekleri için gerçek zamanlı garanti.
- **`unsafe`:** ham işaretçiler, `transmute`, FFI ve özel tahsis ediciler yalnızca gerekçeli `unsafe` bloğunda; güvenli alt küme tanımsız davranış içermez.

**Kapsam sınırı:** Kütüphane düzeyinde bir döngü toplayıcı (`Gc<T>`) çekirdekte yoktur. 1.x'te topluluk paketi olarak yazılabilir; dilin tür sistemi ve standart kütüphanesi ona bağımlı olmaz. "Sonra GC ekleriz" bir tasarım seçeneği değildir.

## Sonuçlar

**Olumlu:**

- Sıfır GC duraklaması, öngörülebilir bellek ve deterministik kaynak yönetimi (`Drop`, RAII).
- Küçük çalışma zamanı: wasm, gömülü ve GPU çekirdeklerinde rahat çalışma; statik ikili < 1 MB, başlangıç < 2 ms hedefi.
- Döngüsel grafikler iki öngörülebilir araçla çözülür: `Shared`/`Weak` ya da `region`/`Arena` + `Id`.
- Çoğu kodda ömür/ödünç yazılmaz; değer semantiği kopyalamayı ucuz ve güvenli kılar.
- `@noalloc` ile oyun döngüsü, ses, fizik ve çekirdek döngülerde tahsis yokluğu kanıtlanır.
- Sıcak döngüde GC safet noktası olmadığı için vektörleştirme ve kayıt optimizasyonları serbesttir.

**Olumsuz ve bedeller:**

- Döngüsel grafiklerde tasarım disiplini gerekir (`Weak` ya da arena + `Id`); `Weak` unutulursa sızıntı olur ve derleyici bunu yakalayamaz (lint uyarır).
- Paylaşılan değiştirilebilir durum `Mutex<T>`/`Cell<T>`/aktör ister; `Shared<T>` değişmezdir.
- Ödünç denetimi sınırlarda (`inout`, `sink`, `region`, ödünç saklayan kaplar) hâlâ vardır ve bazen kodu yeniden yazdırır. 0.1'de ayrık alan ödünçleri, `inout` dönüşleri ve kapanışlarda `inout` yakalama yoktur; bunlar 0.3'e bırakılmıştır.
- `Shared<T>` atomik sayaç maliyeti ve CoW koleksiyonlarının tek iş parçacıklı olması ek sınırlamalardır.
- Öğrenme eğrisi Rust'tan düşük, Java/Python'dan yüksektir.
- **"Rust'ın yazım yükünü azaltma" iddiası kanıtlanmalıdır.** 0.2'deki ergonomi çalışması (10 program, Rust ve Cantle ile; satır sayısı, ödünç/ömür anotasyonu, ilk derleme hatası, düzeltme süresi) bu iddiayı ölçer. Kazanç %30'un altında kalırsa `inout`/`region` tasarımı sadeleştirilir (Risk 3'ün azaltması ve durdurma kriteri).

**Geriye dönük uyumluluk:** 0.1'de dil kararlı değildir; 1.0'dan sonra bu modeldeki kırıcı değişiklikler yalnızca edition ile yapılabilir.

## Alternatifler

- **İzlemeli GC (Java/Go/Dart/JS):** Duraklama, bellek fazlalığı, bariyer ve çalışma zamanı boyutu hedeflerle çelişir. Reddedildi.
- **İsteğe bağlı/hibrit GC:** Tür sistemini ve ABI'yi ikiye böler, "GC'siz" iddiasını zayıflatır. Reddedildi.
- **ARC (Swift):** Referans sayımını gizler, döngüleri çözmez, maliyeti koda saklar. "Maliyet görünürdür" ilkesiyle çelişir. Reddedildi.
- **Rust modelini olduğu gibi almak:** Güvenli ve kanıtlanmış; ama her yerde ömür yazımı Cantle'nin varlık nedenini çürütür. Reddedildi.
- **Yalnızca bölge tabanlı bellek:** Hızlı ve basit; ama uzun ömürlü paylaşılan ve döngüsel yapılarda kullanışsız. `region`, `Shared`/`Weak`'in yanına konumlandı. Reddedildi.
- **Pony referans yetenekleri:** Yarışsızlığı kanıtlar ama karmaşıklık benimsenmeyi öldürdü ve Pony GC kullanıyor. Üç kavram (kopyala, devret, paylaş) seçildi. Reddedildi.
- **Vale generational references:** Araştırma aşamasında kaldı; fikri yalnızca `Id<T>` tutamacında sade biçimde kullanılır. Reddedildi.
- **Güvenliksiz C/C++ modeli:** Hızlı ama bellek güvenliği yok; "güvenli varsayılan" ilkesiyle çelişir. Reddedildi.
