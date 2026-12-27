# Cantle — Dil, Araç Zinciri, Cantle UI ve Yapay Zeka Yığını için Proje Planı

**Sürüm:** Plan taslağı 0.2 · **Tarih:** 27 Aralık 2026 · **Durum:** Karar bekliyor

> Bu belge bir taahhüt değil, bir yol haritası ve tasarım sözleşmesidir. İçindeki Cantle kod örnekleri tasarım taslağıdır; henüz bir derleyici tarafından doğrulanmamıştır. Amaç, "her şeyi yapan bir dil" hayalini adım adım yayınlanabilir, ölçülebilir ve dürüst bir mühendislik planına çevirmektir. **Cantle'de çöp toplayıcı (garbage collector) yoktur;** bu, planın her bölümüne yansıyan temel karardır.

---

## İçindekiler

1. [Bir dakikada özet](#1-bir-dakikada-özet)
2. [Vizyon, tez ve konumlandırma](#2-vizyon-tez-ve-konumlandırma)
3. [Önceki sanat: ne öğrendik, Cantle nerede farklı](#3-önceki-sanat-ne-öğrendik-cantle-nerede-farklı)
4. [Tasarım ilkeleri](#4-tasarım-ilkeleri)
5. [Dil tasarımı](#5-dil-tasarımı)
6. [Bellek modeli: GC'siz güvenlik](#6-bellek-modeli-gcsiz-güvenlik)
7. [Tür sistemi ve efektler](#7-tür-sistemi-ve-efektler)
8. [Eşzamanlılık ve paralellik](#8-eşzamanlılık-ve-paralellik)
9. [Yapay zeka ve GPU desteği](#9-yapay-zeka-ve-gpu-desteği)
10. [Oyun motoru desteği](#10-oyun-motoru-desteği)
11. [Web, uygulama ve yerel platformlar: Windows, macOS, Linux ve terminal CLI](#11-web-uygulama-ve-yerel-platformlar-windows-macos-linux-ve-terminal-cli)
12. [Cantle UI: sıfırdan arayüz araç seti](#12-cantle-ui-sıfırdan-arayüz-araç-seti)
13. [Derleyici mimarisi](#13-derleyici-mimarisi)
14. [Araç zinciri: CLI, paket yöneticisi, LSP, biçimlendirici, hata ayıklayıcı, playground](#14-araç-zinciri-cli-paket-yöneticisi-lsp-biçimlendirici-hata-ayıklayıcı-playground)
15. [Standart kütüphane](#15-standart-kütüphane)
16. [Yabancı kütüphaneler: tek ekosistem, çok kaynak (Cantle Bridge)](#16-yabancı-kütüphaneler-tek-ekosistem-çok-kaynak-cantle-bridge)
17. [Güvenlik](#17-güvenlik)
18. [Test ve ölçüm](#18-test-ve-ölçüm)
19. [Yol haritası, gerçekçi MVP, efor ve ekip](#19-yol-haritası-gerçekçi-mvp-efor-ve-ekip)
20. [Depo yapısı](#20-depo-yapısı)
21. [GitHub, lisans, yönetişim ve sürüm süreci](#21-github-lisans-yönetişim-ve-sürüm-süreci)
22. [Benimsenme: milyonlara ulaşma stratejisi](#22-benimsenme-milyonlara-ulaşma-stratejisi)
23. [İsimlendirme notu](#23-isimlendirme-notu)
24. [Riskler ve azaltma planı](#24-riskler-ve-azaltma-planı)
25. [Karar vermen gereken açık sorular](#25-karar-vermen-gereken-açık-sorular)
26. [Kaynaklar](#26-kaynaklar)

---

## 1. Bir dakikada özet

**Ne:** Cantle, üç büyük hedefi tek bir kod tabanında birleştirmeyi deneyen yeni bir programlama dili ve çevresindeki yığın:

1. **Sistem düzeyinde hız, GC'siz:** Rust/C++ sınıfı çalışma zamanı performansı. Çöp toplayıcı yoktur; duraklama, GC iş parçacığı, yığın taraması, yazma bariyeri yoktur. Bellek güvenliği sahiplik/ödünç kurallarıyla, deterministik yıkımla (`drop`) ve bölge (arena) tahsisiyle sağlanır.
2. **Yapay zeka için birinci sınıf destek:** Dile gömülü tensörler, otomatik türev (`grad`), biçim (shape) kontrolü, GPU çekirdekleri, SIMD ve önbellek dostu veri düzeni; Python ekosistemine köprü.
3. **Web, uygulama, oyun ve arayüz:** Tek dille web sayfası, Windows/macOS/Linux'ta yerel uygulama, 2D/3D oyun; terminalde birinci sınıf bir CLI aracı; ve bu işin kalbi olan, sıfırdan yazılmış **Cantle UI** arayüz araç seti.

**Tez (tek cümle):** Cantle "her işi en iyi yapan dil" olmaya çalışmaz; **GC'siz güvenli bellek yönetimini Rust'ın yazım yükü olmadan** sunan ve **AI, web, arayüz, oyun ve yerel uygulamayı standart kütüphanenin birinci sınıf üyesi** sayan tek bir dil olmaya çalışır.

**Bellek modeli (en kritik tasarım kararı):** Cantle'de **GC yoktur** ve bu, sonradan kapatılabilen bir özellik değil, dilin temelidir. Rust'ın hızının ve öngörülebilirliğinin kaynağı olan GC'sizlik, Cantle'nin de kaynağıdır. Cantle'nin Rust'a göre farkı, GC'siz güvenliği **daha az yazım yüküyle** sunmasıdır:

- **Değer semantiği varsayılan:** struct, enum, liste, metin, harita... hepsi değer türüdür; atama kopyadır, koleksiyonlarda copy-on-write ile O(1)'dir; kapsam sonunda deterministik olarak yıkılır.
- **Parametre modları:** `let` (salt-okunur ödünç), `inout` (değiştirilebilir ödünç), `sink` (sahiplik devri). Günlük kodda ömür (lifetime) yazılmaz; ömürler derleyici tarafından çıkarılır.
- **Döngüsel ve paylaşımlı grafikler:** `Shared<T>` / `Weak<T>` (referans sayımı; döngüyü `Weak` kırar) veya `region` / `Arena<T>` (toplu tahsis, tek hamlede serbest bırakma, döngüye izin verir). İkisi de GC değildir; maliyeti açıktır.
- **Sıcak yollar:** `@noalloc` özniteliği ile derleyici, o fonksiyonun heap tahsisi yapamayacağını kanıtlar. Oyun döngüsü, ses, fizik, çekirdek döngüler ve GPU çekirdekleri bu kurala tabidir.

Bedeli dürüstçe söylenir: döngüsel veri yapıları Rust'taki gibi biraz daha fazla tasarım ister (`Weak` ya da arena + indeks); paylaşılan değiştirilebilir durum `Mutex<T>`/aktörlerle yapılır; ödünç denetimi sınırlarda (inout/sink/region) hâlâ vardır. Karşılığında: **sıfır GC duraklaması, öngörülebilir bellek, küçük çalışma zamanı, wasm/embedded/GPU'da rahat çalışma.**

**Yabancı kütüphaneler:** Cantle, diğer dillerin kütüphanelerini "tek ekosistem" gibi kullanmayı hedefler: `cantle add` ile C/C++, Python, JavaScript/TypeScript, Rust, JVM, .NET ve WASM kaynaklı paketler eklenir; her biri **Cantle Bridge** adı verilen köprü katmanıyla güvenli, tipli bir Cantle API'sine dönüşür. Bu, sihir değildir: her köprünün maliyeti, güvenlik sınırı ve sınırlamaları vardır (Bölüm 16) ve plan bunları gizlemez.

**Dürüst ölçek:** Yeni bir dil + araç zinciri + UI araç seti + AI yığını, **3–5 kişilik bir ekip için 4–5 yıllık**, **tek kişi tam zamanlı için 8–12 yıllık** bir iştir. Bu, karamsarlık değil, kalibrasyon: Roc 0.1.0'a sekiz yılda ulaştı (ve derleyicisini 300 bin satırla Rust'tan Zig'e yeniden yazdı), Mojo 2022'den 1.0'a dört yılda ve Qualcomm/Modular finansmanıyla geldi, Carbon dört yıl sonra hâlâ deneysel, Vale arşivlendi. Plan bu yüzden **ilk yayınlanabilir hedefi küçük tutar**:

> **İlk kilometre taşı — Cantle 0.1 "Kıvılcım":** Dilin çekirdeği (fonksiyon, struct, enum, desen eşleme, generikler, arayüzler, `Option`/`Result`, modüller), GC'siz bellek modelinin ilk hâli (değer semantiği, `let`/`inout`/`sink`, `Box`, `Shared`/`Weak`, `@noalloc`), LLVM ile AOT derleme, C FFI, Windows/macOS/Linux'ta çalışan `cantle` CLI'ı (new/build/run/test/fmt), dar bir standart kütüphane ve LSP'nin ilk sürümü. **AI, UI, oyun, async, wasm, paket kayıt sunucusu yok.** Solo tam zamanlı ~8–11 ay, iki kişiyle ~5–6 ay.

**Şimdi alınması gereken 6 karar** (ayrıntılar Bölüm 25'te):

| # | Karar | Öneri |
|---|---|---|
| 1 | Derleyici hangi dille yazılsın? | **Rust** (LLVM + Cranelift arka uçları, salsa ile artımlı derleme). Kendi kendini derleme (self-hosting) 1.x sonrası hedef. |
| 2 | Bellek modeli | **GC yok.** Değer semantiği varsayılan + `let`/`inout`/`sink` + çıkarılan ömürler + `Box`/`Shared`/`Weak` + `region` (0.2) + `@noalloc` doğrulaması. |
| 3 | Efekt sistemi (async, io, gpu, grad) | 0.1'e girmez; 0.3'te `async`, 0.4'te `grad` ile başlar. |
| 4 | Lisans | **MIT OR Apache-2.0** çift lisans (Rust modeli), CLA yok, DCO var. |
| 5 | İsim ve kurumsal kimlik | GitHub org `cantle-lang`, site `cantle.dev`; 0.1'den önce marka/tescil araştırması. |
| 6 | İlk sürüm kapsamı | Bölüm 19'daki "Kıvılcım" listesi; listeye yeni özellik eklenmez. |

---

## 2. Vizyon, tez ve konumlandırma

### 2.1 Problem: bir uygulama, beş dil ve bir GC vergisi

Bugün ciddi bir yazılım genellikle şöyle dağılır:

- Model ve veri işleme **Python**'da (PyTorch, JAX, pandas),
- Sıcak çekirdekler **C++/CUDA**'da,
- Sunucu **Rust/C++/Go**'da,
- Arayüz **TypeScript**'te (React/Svelte),
- Oyun veya grafik **C++/C#**'da (Unreal, Unity).

Her sınır bir **FFI** (yabancı fonksiyon arayüzü), bir dil, bir araç zinciri, bir derleme betiği ve bir hata kaynağıdır. Python kolaydır ama yavaştır; Rust hızlı ve güvenlidir ama öğrenme eğrisi dik ve geliştirme hızı düşüktür; C++ hızlıdır ama bellek güvenliği yoktur; JavaScript web'de kraldır ama sistem ve AI işlerinde zayıftır; Java/Go/Dart/JS gibi diller GC vergisi öder (duraklama, bellek şişmesi, öngörülemez gecikme); Mojo AI'ya odaklanmıştır ama web, arayüz ve oyun derdi yoktur. Hiçbiri "**GC'siz hızlı çekirdek, kolay yazılan üst katman, aynı dil ve aynı araçlarla, tüm dillerin kütüphanelerine tek kapıdan erişim**" demez.

### 2.2 Tez

> **Cantle, GC'siz güvenli bellek yönetimini Rust'ın yazım yükü olmadan sunan ve yapay zeka, web, arayüz, oyun ve yerel uygulamayı standart kütüphanenin birinci sınıf üyesi sayan tek bir dildir.**

Bu cümlenin üç yarısı da iddia sahibidir:

1. **GC yoktur; güvenlik sahiplik ve değer semantiğiyle gelir.** Rust'ın kanıtladığı gibi, GC olmadan da bellek güvenliği mümkündür. Cantle bunu bir adım ileri taşır: ödünç denetimini her satıra yaymak yerine değer semantiği, parametre modları ve çıkarılan ömürlerle günlük kodu ödünç yazmadan yazdırır; denetimi sınırlara (paylaşım, bölge, FFI) yoğunlaştırır.
2. **Maliyet görünürdür.** `Shared<T>`'ın atomik sayaç maliyeti, `region`'ın toplu serbest bırakması, `@noalloc`'un sıfır tahsisi, FFI sınırının kopyası: hepsi türde, öznitelikte veya araçta görünür.
3. **AI, web, UI, oyun ve yerel uygulama dilin kütüphanesidir.** Tensör ve türev bir paket değil, dilin parçasıdır. Arayüz DSL'i ayrı bir framework değil, dilin kendi sözdizimiyle yazılır. `cantle build --target wasm` ve `cantle build --target windows` birinci sınıf hedeflerdir.

### 2.3 Neden şimdi?

- **Donanım heterojenleşti:** CPU + GPU + NPU aynı makinede; tek dille bunlara kod yazmak eskisinden daha değerli.
- **Derleyici altyapısı olgunlaştı:** LLVM, MLIR, Cranelift, WebGPU/wgpu, WASI ve Component Model; sıfırdan arka uç yazmak artık gereksiz bir risktir.
- **Rust ekosistemi, derleyici yazmayı hızlandırdı:** Parser, salsa (artımlı sorgu motoru), tower-lsp, inkwell gibi olgun parçalar var.
- **GC'sizliğin değeri arttı:** Gerçek zamanlı AI çıkarımı (edge, mobil, robotik, oyun), düşük gecikmeli sunucular ve enerji verimliliği GC duraklamalarını affetmiyor.
- **AI'da Python'dan çıkma baskısı büyüdü:** Dağıtım, gecikme, maliyet ve güvenlik; "araştırma Python'da, üretim başka dilde" sürtünmesi arttı.
- **Alan kapanmadı:** Mojo 1.0 Ağustos 2026'da açık kaynak oldu; ama hâlâ web, UI, oyun, yerel uygulama ve "tüm dillerin kütüphanelerine tek kapı" birleşimini hedefleyen olgun bir dil yok.

### 2.4 "En iyi dil" iddiası üzerine dürüst bir not

"En hızlı", "en performanslı", "en verimli" tek eksenli bir sıralama değildir; dil tasarımı ödünleşimlerden (trade-off) oluşur: hız ↔ geliştirme hızı, güvenlik ↔ esneklik, basitlik ↔ güç, derleme süresi ↔ optimizasyon. Bu yüzden Cantle'nin iddiası "her metrikte birinci" değil, **belirli metriklerde ölçülebilir hedefler** olmalıdır:

| İddia | Ölçüm | Hedef (1.0 için) |
|---|---|---|
| Çekirdek hız | Bilinen sistem benchmark'ları (n-body, spectral-norm, mandelbrot, JSON ayrıştırma, sıralama) | Rust'ın %10–20'si içinde (aynı algoritma, aynı optimizasyon seviyesi) |
| GC duraklaması | Tüm çalışma zamanı | **0 ms** — GC yok |
| Tahsis denetimi | `@noalloc` fonksiyonlar | Derleme zamanında %100; sıfır heap tahsisi |
| Bellek güvenliği | `unsafe` dışındaki kod | Tanımsız davranış (UB) yok; veri yarışı yok; sızıntı yok (deterministik `drop`) |
| Döngüsel grafik maliyeti | `Shared`+`Weak` ile ağaç; arena ile sahne grafiği | Rust `Rc`/`Weak` seviyesinde |
| Derleme süresi | 100 bin satırlık proje, artımlı | Rust'ın altında (hedef: 2x daha hızlı) |
| Başlangıç süresi / ikili boyut | Merhaba dünya | < 2 ms, < 1 MB (statik) |
| AI | Küçük MLP eğitimi, transformer çıkarımı, ONNX modeli çalıştırma | PyTorch ile aynı doğruluk, 0.8x–1.2x hız |
| Arayüz | 10 bin düğümlü ağaç, 60/120 fps | Kare bütçesi < 16 ms / < 8 ms, kare içinde sıfır GC (zaten GC yok) |

Bu hedefler **iddiadır, garanti değil**; her sürümde `benchmarks/` klasöründeki ölçümlerle yayınlanır, kaybedilen yerler de yazılır (Bölüm 18).

### 2.5 Cantle ne değildir

- **GC'li bir dil değildir.** Java, Go, Dart, JavaScript, C# gibi çalışma zamanı çöp toplamaz. GC'sizlik bir "seçenek" değil, temeldir; çünkü hedef, öngörülemez duraklamalar olmadan çalışan hızlı yazılımdır.
- **JavaScript'in veya Python'un üst kümesi değildir.** "Tüm dillerin fonksiyonlarını birleştirmek" sözdizimsel bir birleşim değil, **semantik bir sentezdir**: JS'den ergonomiyi (kapanışlar, async, tek iş parçacıklı olay döngüsü), Python'dan okunabilirliği ve "piller dahil" felsefesini, Rust'tan güvenliği ve araçları, C++'tan sıfır maliyetli soyutlamayı, Go'dan basit eşzamanlılığı alır; ama hepsini tek bir bellek ve tür modeline oturtur.
- **C++'ın bir günde yerini alacak bir proje değildir.** C++ ile yan yana çalışır (C ABI), onun kütüphanelerini çağırır.
- **PyTorch/CUDA'nın rakibi değildir.** PyTorch'u çağırır, ONNX modellerini çalıştırır, kendi çekirdeklerini yazar; "Python'un yerine geçmek" değil, "Python ile üretim arasındaki köprüyü kısaltmak" hedefidir.
- **"Tüm kütüphaneleri sihirle kullanma" vaadi değildir.** Her yabancı kütüphane bir köprü (bridge) ister; köprüler otomatik üretilebilir ama bedava değildir (Bölüm 16).
- **1.0'dan önce kararlılık vaat etmez.** 0.x sürümlerinde dil değişebilir (edition mekanizmasıyla, Bölüm 21).

### 2.6 İlk kitle

Cantle'nin ilk kullanıcısı "Python'da prototip yapıp Rust/C++'ta yeniden yazmak zorunda kalan" geliştiricidir. İkinci kitle: tek kod tabanıyla web + masaüstü + mobil arayüz isteyen küçük ekipler. Üçüncü kitle: oyun/grafik meraklıları ve dil meraklıları (Rust/Zig/Odin toplulukları). Dördüncü kitle: gecikmeye duyarlı sunucu/edge/robotik geliştiricileri. Topluluk stratejisi bu dört kitleye göre kurgulanır (Bölüm 22).

---

## 3. Önceki sanat: ne öğrendik, Cantle nerede farklı

Aşağıdaki tablo, 2026 sonu itibarıyla durumları doğrulanmış dillerin Cantle tasarımına etkisini özetler. Amaç "onlar şöyle yapmış, biz de yapalım" değil; **hangi fikrin işe yaradığını, hangisinin yıllar aldığını ve nerede farklılaşacağımızı** görmek.

| Dil | Ana fikir | Cantle'ye ders | Cantle'nin farkı |
|---|---|---|---|
| **Rust** | Sahiplik (ownership) + ödünç denetimi, GC yok, trait'ler, Cargo | GC'siz güvenlik mümkün ve hızlı; araç zinciri (Cargo, clippy, rustfmt) bir dilin kaderini belirler; bedeli öğrenme eğrisi ve derleme süresi | Ödünç denetimini her yere yaymak yerine değer semantiği + `let`/`inout`/`sink` + çıkarılan ömürler; denetim sınırlara yoğunlaşır. Rust ayrıca **derleyicimizin dili**. |
| **C++** | Sıfır maliyetli soyutlama, RAII, şablonlar, ham hız | Mikro işlemlerde (çekirdek döngüler, SIMD, bellek düzeni) hâlâ referans; UB ve derleme süresi en büyük yara | C ABI üzerinden tam uyum, güvenli varsayılan, `unsafe` görünür, `@noalloc` doğrulaması |
| **Zig** | comptime, bellek ayırıcıyı parametre geçirme, C interop | C interop iyi tasarlanmazsa her şey yavaşlar; comptime güçlü ama derleyiciyi ve hata mesajlarını karmaşıklaştırır; hâlâ 1.0 öncesi (0.16) | comptime yerine const generics + sınırlı `const fn`; C interop birinci sınıf |
| **Odin** | Veri odaklı tasarım, oyun/grafik nişi, C interop | Net bir niş + küçük topluluk ayakta kalır | Oyun bir niş değil, dikey hedeflerden biri |
| **Mojo** | Python sözdizimi + sahiplik + MLIR; CPU/GPU/AI hızlandırıcıları; 1.0 (Ağu 2026) ve açık kaynak (Apache-2.0, LLVM istisnalarıyla); Modular artık Qualcomm'un | AI dili olmak Python ekosistemi olmadan neredeyse imkânsız; donanım desteği ve finansman yıllar ister | Python'u **değiştirmeye** değil **köprülemeye** odaklanır; AI'ın yanı sıra web/UI/oyun/yerel hedefler |
| **Hylo** (eski Val) | Değiştirilebilir değer semantiği (MVS), `let`/`inout`/`sink` parametreler, generic programlama, LLVM; derleyici Swift ile yazılmış | Değer semantiği + parametre modları güçlü, sade bir temel; ömür yazmadan güvenlik; ama döngüsel grafik desteği zayıf, ekosistem yok, araştırma dili | MVS'yi temel alır; üstüne `Shared`/`Weak` ve `region`/arena ile döngüsel grafikleri çözer; ürünleşme hedefi |
| **Vale** (arşivlendi) → **Valen** | Generational references, bölgeler, "Fearless FFI" | Bellek güvenliği araştırması yıllar sürer; tek kişilik projeler tükenir; fikirler yaşar ama ürün gerekir | Bölgeleri basit tutar, araştırma nesnesi yapmaz, ürün odaklı ilerler |
| **Pony** | Aktör + referans yetenekleri (reference capabilities), ORCA GC | Veri yarışsızlığını tür sistemiyle kanıtlamak mümkün; ama yetenek karmaşıklığı benimsenmeyi engelledi; GC hâlâ var | GC yok; basitleştirilmiş `send` modeli: aktörlere yalnızca `send`-güvenli değerler gider |
| **Swift** | ARC, değer semantiği, protokoller, SwiftUI ile dil–arayüz birlikte | Arayüz araç seti dile ivme kazandırır; ARC (referans sayımı) döngüleri çözmez, atomiklik ve gizli maliyet getirir | ARC yok: değer semantiği + çıkarılan ömürler; paylaşım açıkça `Shared<T>`/`Weak<T>` ile istenir |
| **Julia** | Çoklu yöntem dağıtımı, JIT, bilimsel hesaplama, GC | JIT + REPL araştırmada harika; AOT dağıtım, küçük ikili ve GC gecikmesi zor | AOT varsayılan, JIT isteğe bağlı (REPL, `@hot`); GC yok |
| **Dart** | GC'li, arayüz için doğdu, JIT→AOT, Flutter'ın dili, wasm | **Arayüz dili olmak 10 yıllık bir taahhüttür** (Dart 2011 → Flutter 2018); arayüz ağaçları GC'ye çok yatkındır | Cantle UI, GC'siz bir arayüz ağacı tasarlamak zorunda (arena + jenerasyonlu tutamaçlar); bu zor ama farklılaştırıcı |
| **Gleam** | BEAM üzerinde tip güvenli, küçük, mükemmel hata mesajları | Küçük dil + net hedef + iyi araçlar = topluluk | Hata mesajı kültürünü 0.1'den itibaren standart yapar |
| **Roc** | Fonksiyonel, "platform" kavramı; 0.1.0 Aralık 2026'da, **sekiz yıl sonra**; derleyici Rust'tan Zig'e yeniden yazıldı (~300 bin satır, 487 gün) | Derleyici yazmak pahalı, yeniden yazmak daha pahalı; arka ucu hazır almak şart | Baştan LLVM/Cranelift; sıfırdan arka uç yok |
| **Carbon** | C++ geçiş yolu, Google desteği; 2022'den beri deneysel, 0.1 hedefi 2026 sonu | Kurumsal destek bile yavaşlatır; "C++'ın yerine geçmek" on yıllık iş | C++ ile yarışmak değil, yan yana çalışmak |
| **V** | Basitlik, çok hızlı derleme, C'ye çevirme, GC'siz (autofree deneysel) | Basitlik ve derleme hızı cazip; ama olgunluk ve ekosistem ayrı iş | Hız için güvenlikten vazgeçmez; Rust seviyesinde güvenilirlik hedefler |
| **Crystal** | Ruby benzeri sözdizimi, GC, LLVM | Güzel sözdizimi tek başına yetmez; GC gecikmesi sistem işlerinde sınır; niş + topluluk gerekir | Sözdizimi değil, GC'siz bellek modeli ve ekosistem farkı |

**Tablonun söylediği altı şey:**

1. **Dil olgunlaşması 8–10 yıl sürer.** Roc 8 yıl, Mojo 4 yıl (milyonlarca dolarlık finansmanla), Carbon 4 yıl sonra hâlâ deneysel. Cantle planı bu gerçeğe göre fazlara ayrılır; "1.0" en erken 4–5 yıl sonra (ekiple).
2. **GC'siz güvenlik hâlâ açık bir araştırma sorusu.** Hylo (değer semantiği), Vale (generational references), Pony (yetenekler) farklı cevaplar; hiçbiri kütlesel benimsenme kazanmadı. Cantle'nin cevabı (değer semantiği + çıkarılan ömürler + `Shared`/`Weak` + bölgeler) **yeni bir araştırma iddiası değil**, bilinen fikirlerin ürünleşmiş birleşimidir; yenilik, bunların tek bir dilde ve araç zincirinde birleşmesidir.
3. **AI dili olmak = ekosistem + donanım + dağıtım.** Mojo'nun Python uyumluluğu tesadüf değil. Cantle Python ekosistemiyle köprü kurar; onu yeniden yazmaya kalkmaz.
4. **Arayüz dili olmak on yıllık taahhüt.** Dart bunun kanıtı. Cantle UI, dilden sonra değil, onunla birlikte ama **ayrı bir ekip/faz** olarak büyür. GC'siz bir arayüz ağacı, Dart/Flutter'ın yaptığının tersidir ve teknik olarak en zor parçamızdır.
5. **Sözdizimi birleştirmek değer üretmez; semantik birleştirmek üretir.** Cantle'nin değeri, tüm bu dillerden aldığı fikirleri tek bir bellek/tür modelinde eritmesidir.
6. **Her başarılı yeni dil bir nişte kazandı** (Swift: Apple ekosistemi, Julia: bilim, Gleam: BEAM, Odin: oyun/grafik, Crystal: Ruby ergonomisi). Cantle'nin nişi: **"GC'siz hızlı çekirdek, Rust'tan az yazım yükü, AI + web + arayüz + oyun aynı dilde, tüm dillerin kütüphanelerine tek kapı"**.

**Cantle'nin farkı, üç cümlede:** (1) GC yoktur; bellek güvenliği değer semantiği, çıkarılan ömürler, `Shared`/`Weak` ve bölgelerle sağlanır — Rust'ın hızı, Rust'ın yazım yükü olmadan. (2) Tensör, türev ve biçim (shape) dilin tür ve efekt sistemine gömülüdür. (3) Arayüz DSL'i, web hedefi, oyun ECS'si, yerel CLI ve yabancı kütüphane köprüleri aynı dilin resmi parçalarıdır.

---

## 4. Tasarım ilkeleri

Bu ilkeler, sonraki her kararda hakemdir. Bir özellik bu ilkelerden biriyle çelişiyorsa, özellik reddedilir veya yeniden tasarlanır.

1. **GC yoktur.** Çalışma zamanı çöp toplamaz. Bellek ya değer olarak (stack/inline, deterministik `drop`), ya sahiplikle (`Box`, `sink`), ya referans sayımıyla (`Shared`/`Weak`, maliyeti açık), ya da bölgeyle (`region`, toplu serbest) yönetilir. "Sonra GC ekleriz" bir tasarım seçeneği değildir.
2. **Varsayılan güvenli, `unsafe` görünür.** Tanımsız davranış yalnızca `unsafe` bloğunda ve denetlenebilir biçimde mümkündür. `unsafe` bir kaçış kapısıdır, yaşam biçimi değil.
3. **Değer semantiği varsayılan, taklit değil.** Atama kopyadır (koleksiyonlarda copy-on-write); referans paylaşımı açıkça istenir (`Shared<T>`).
4. **Maliyet görünürdür.** Tahsis, referans sayımı, kopyalama, FFI sınırı, async bekleme, bölge ömrü: hepsi ya türde ya öznitelikte ya araçta görünür. "Gizli maliyet" yoktur.
5. **Az sözdizimi, çok tutarlılık.** Aynı işi yapmanın tek belirgin yolu vardır. Sözdizimi yeniliği değil, tutarlılık hedeflenir.
6. **Hata mesajları ürünün parçasıdır.** Her tanının bir kodu, açıklaması, örneği ve mümkünse düzeltme önerisi vardır. "Anlaşılmaz derleyici hatası" bir hata olarak raporlanır.
7. **Araçlar dille birlikte doğar.** Biçimlendirici, LSP, test, benchmark, dokümantasyon, paket yöneticisi ve hata ayıklayıcı sonradan eklenen eklentiler değil, dilin standardıdır.
8. **Kütüphane dostudur.** C ABI'ye doğrudan çıkış, Python/JS ile sürtünmesiz köprü, mevcut C/C++/Rust kütüphanelerini "ikinci sınıf vatandaş" yapmama; tek paket yöneticisi, tek kilit dosyası.
9. **Ölçülemeyen iddia edilmez.** Performans, boyut, derleme süresi: hepsi tekrarlanabilir benchmark'larla ölçülür ve kaybedilen yerler de yayınlanır.
10. **Küçük başla, yayınla, genişlet.** Her sürüm kendi başına kullanılabilir bir dikey dilimdir (vertical slice). "Bir gün her şey hazır olacak" değil, "her altı ayda bir kullanılabilir bir şey" ilkesi.

---

## 5. Dil tasarımı

Bu bölümdeki kodlar **tasarım taslağıdır**: sözdiziminin ve semantiğin ne olacağını gösterir, derlenmiş çıktı değildir. Amaç, özellikleri tek tek değil, **birlikte tutarlı** görmek.

### 5.1 Cantle 60 saniyede

```cnt
// merhaba.cnt
use std.io.print

fn main() {
    let ad = "dünya"
    print("Merhaba, {ad}!")
}
```

```cnt
// tur.cnt — dilin ana hatları
use std.io.print

struct Nokta { x: Float, y: Float }

impl Nokta {
    fn uzaklik(self, diger: Nokta) -> Float {
        let dx = self.x - diger.x
        let dy = self.y - diger.y
        (dx * dx + dy * dy).sqrt()
    }
}

enum Sekil {
    Daire(r: Float),
    Dikdortgen(w: Float, h: Float),
}

fn alan(s: Sekil) -> Float {
    match s {
        Daire(r)         => 3.14159 * r * r,
        Dikdortgen(w, h) => w * h,
    }
}

fn main() {
    let sekiller = [Daire(1.0), Dikdortgen(2.0, 3.0)]
    let toplam = sekiller.iter().map(alan).sum()
    print("Toplam alan: {toplam}")

    let a = Nokta(x: 0.0, y: 0.0)
    let b = Nokta(x: 3.0, y: 4.0)
    print("Uzaklık: {a.uzaklik(b)}")
}
```

Bu 30 satırda dilin karakteri görünür: bloklu sözdizimi, ifade odaklı gövde (`match` bir değer döndürür), toplam tipler (enum), desen eşleme, metotlar, kapanışlar, metin enterpolasyonu, `let` ile değişmezlik.

### 5.2 Sözdizimi kararları

| Konu | Karar | Gerekçe |
|---|---|---|
| Bloklar | `{ }`, noktalı virgül yok (satır sonu ayırır) | C/JS/Rust aşinalığı; kopyala-yapıştırdan doğan girinti hataları yok |
| İfade odaklılık | Blok, `if` ve `match` bir değer döndürür; `return` erken çıkış için | Daha az `let sonuc = ...` boilerplate'i |
| Değişmezlik | `let` değişmez, `var` değişken; `var` açıkça yazılır | Varsayılan güvenli |
| Tip çıkarımı | Yerel (lokal) çıkarım; **fonksiyon imzaları açık** | Hızlı derleme, net API, iyi hata mesajı |
| Null | Yok; `Option<T>` | Null hatası sınıfını ortadan kaldırır |
| İstisna | Yok; `Result<T, E>` + `?`; `panic` yalnızca hata (bug) için | Gizli kontrol akışı yok; maliyet görünür |
| Kapanış | `|x| x + 1` | Kısa, JS/Python'a yakın |
| Metin | UTF-8; enterpolasyon `"{x}"`; `String` değişmez değer türü | Güvenli, kopyalanabilir |
| Aralık | `0..<n` (hariç), `0..=n` (dahil) | Net |
| Adlandırma | Tipler `CamelCase`, fonksiyon/değişken `snake_case`, sabit `UPPER_SNAKE` | Tek biçim, biçimlendirici zorlar |
| Öznitelik | `@noalloc`, `@gpu`, `@hot`, `@derive(...)`, `@deprecated("...")` | Dilin dışına taşmadan meta veri |
| `self` | Alıcı; `inout self` değiştiren metot; `sink self` tüketen metot | Değer semantiğiyle tutarlı |

### 5.3 Parametre modları: kopya yok, sürpriz yok

Değer semantiğinin püf noktası, büyük bir değeri fonksiyona verirken kopyalamamaktır. Cantle'de üç parametre modu vardır (Hylo'nun kanıtladığı modelin sadeleştirilmiş hâli):

- **Varsayılan (`let`):** salt-okunur ödünç. Kopya yoktur; fonksiyon değeri değiştiremez.
- **`inout`:** dışlayıcı, değiştirilebilir ödünç. Çağrı yerinde `&x` yazılır; çağrı süresince `x` başka yerde kullanılamaz.
- **`sink`:** sahipliği devralır (taşıma). Çağıran, değeri bir daha kullanamaz.

```cnt
struct Tampon { veri: List<u8> }

fn uzunluk(b: Tampon) -> Int { b.veri.len() }            // ödünç: kopya yok
fn ekle(inout b: Tampon, bayt: u8) { b.veri.push(bayt) } // değiştirir
fn tuket(sink b: Tampon) -> List<u8> { b.veri }          // sahipliği alır

fn main() {
    var b = Tampon(veri: [])
    ekle(&b, 1)
    let n = uzunluk(b)
    let veri = tuket(b)        // b artık kullanılamaz; kullanırsan derleme hatası
    print("{n} bayt, {veri.len()} öğe")
}
```

Bu üç mod, Rust'ın ödünç denetiminin günlük hayatta gereken %90'ını **ömür (lifetime) yazmadan** sağlar. Ömürler derleyici tarafından çıkarılır; kaçan (escape eden) bir ödünç derleme hatasıdır (Bölüm 6.4).

### 5.4 Yapılar, enumlar, desen eşleme

```cnt
@derive(Eq, Show, Clone)
struct Kullanici {
    ad: String,
    yas: Int,
}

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

`match` kapsayıcıdır (exhaustive): bir varyantı unutursan derleyici söyler. `if` guard'ları ve `..` ile kalan alanları yok sayma desteklenir.

### 5.5 Arayüzler ve generikler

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

- **Statik dağıtım (0.1):** generikler monomorfize edilir; sıfır maliyetli, sıfır sanal tablo.
- **Dinamik dağıtım (0.2):** `any Alan` ile tür silme; gerekli olduğunda açıkça yazılır.
- **Coherence kuralı:** `impl` ya türün ya da arayüzün sahibi olan pakette yazılabilir (Rust'ın yetim kuralı). Uzantı metotları 0.2'de, aynı kuralla.

### 5.6 Hata yönetimi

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

`?` hem `Result` hem `Option` üzerinde çalışır. `Result`'ı yok saymak `@must_use` kuralıyla uyarıdır. `panic("...")` yalnızca "buraya asla gelinmemeli" durumları içindir; kütüphaneler `panic` yerine `Result` döndürür.

### 5.7 Modüller, paketler, testler

```cnt
// src/geo.cnt
pub struct Nokta { pub x: Float, pub y: Float }

// src/main.cnt
mod geo
use geo.Nokta

fn main() {
    let p = Nokta(x: 1.0, y: 2.0)
    print("{p.x}")
}

test "nokta toplamı" {
    let p = Nokta(x: 1.0, y: 2.0)
    expect p.x + p.y == 3.0
}

bench "nokta oluşturma" {
    Nokta(x: 1.0, y: 2.0)
}
```

Dosya = modül; klasör = modül ağacı; paket = `Cantle.toml` ile tanımlı en küçük derleme birimi. Testler ve benchmark'lar dile gömülüdür (`test`, `bench`, `expect`), üretim derlemesine girmez.

### 5.8 `unsafe` ve düşük seviye

```cnt
@repr(c)
struct Baslik { uzunluk: u32, tur: u16 }

unsafe fn tamponu_kopyala(kaynak: *u8, hedef: *mut u8, n: Int) {
    var i = 0
    while i < n {
        *hedef.add(i) = *kaynak.add(i)
        i += 1
    }
}
```

`unsafe` bloğu veya `unsafe fn` dışında ham işaretçi yoktur. `unsafe` içindeki her tehlikeli işlem gerekçesiyle yorumlanmak zorundadır (`cantle lint` "unsafe gerekçesi eksik" uyarısı verir). C ABI'ye çıkan fonksiyonlar `extern "c"` ile yazılır (Bölüm 16).

---

## 6. Bellek modeli: GC'siz güvenlik

### 6.1 Neden GC yok?

Çöp toplayıcı (garbage collector), programın kullanılmayan belleği otomatik bulup boşaltan çalışma zamanı bileşenidir. Rahatlık sağlar; karşılığında şunları ister:

- **Duraklama (pause):** Dünya durdurulursa (stop-the-world) uygulama donar; eşzamanlı toplayıcılarda bile gecikme dağılımının kuyruğu (p99) bozulur. Oyunlarda kare atlaması, seste çıtırtı, robotikte geç kalan kontrol, sunucuda gecikme sıçraması.
- **Bellek fazlalığı:** Tipik olarak 1.5–3x; tepe noktası öngörülemez.
- **CPU ve enerji:** GC iş parçacıkları, yazma bariyerleri (write barrier), yığın taraması; sıcak döngüde bedava değildir.
- **Çalışma zamanı büyüklüğü:** GC + zamanlayıcı + meta veri; wasm, gömülü (embedded) ve GPU çekirdeklerinde ciddi yük.
- **Öngörülemezlik:** "Bu kod ne kadar sürer?" sorusunun cevabı GC'ye bağlı olur.

Rust, 10 yılda gösterdi ki **GC olmadan da bellek güvenliği mümkündür** ve bu, endüstrinin en zorlu alanlarında (işletim sistemi parçaları, tarayıcı motorları, sunucular, oyun motorları) kullanılabilir. Cantle bu kanıtı temel alır: **GC yoktur.**

Ama Rust'ın bir bedeli vardır: öğrenme eğrisi, her yerde ömür (lifetime) yazmak, ödünç denetleyicisiyle mücadele, `Rc<RefCell<T>>` gibi kaçış yolları, async ile ödünçlerin birleşince karmaşıklaşması. Cantle'nin bahsi şudur: **Rust'ın hızı, Rust'ın yazım yükünün büyük kısmı olmadan.**

### 6.2 Yapı taşları

| Araç | Ne sağlar | Maliyet | Ne zaman kullanılır |
|---|---|---|---|
| **Değer türleri** (`struct`, `enum`, `List`, `Map`, `String`...) | Satır içi/stack yaşam, atamada kopya (koleksiyonlarda copy-on-write), kapsam sonunda deterministik `drop` | Sıfır çalışma zamanı yükü; kopya O(1) (CoW) | **Varsayılan: her şey** |
| **Parametre modları** (`let`, `inout`, `sink`) + çıkarılan ömürler | Kopyasız geçiş, güvenli ödünç, taşıma | Derleme zamanı denetimi | Her fonksiyon çağrısı |
| **`Box<T>`** | Tekil heap sahipliği; özyinelemeli türler, büyük nesneleri taşıma | Bir işaretçi; tek `free` | Özyinelemeli veri, büyük değerler |
| **`Shared<T>` / `Weak<T>`** | Paylaşımlı sahiplik (DAG'lar, grafikler); `Weak` döngüyü kırar | Atomik sayaç (yaklaşık birkaç nanosaniye); sızıntı riski `Weak` unutulursa | Paylaşılan okunur veri, grafikler |
| **`region` / `Arena<T>` + `Id<T>`** | Toplu tahsis, tek hamlede serbest bırakma, döngüye izin | Blok/arena ömrü; dışarı ödünç kaçamaz | Kare başına, istek başına, ayrıştırma, UI ağacı, ECS |
| **`Mutex<T>`, `RwLock<T>`, `Atomic<T>`** | Paylaşılan değiştirilebilir durum | Kilit/atomik maliyeti; kilit sırası dikkat ister | Çok iş parçacıklı paylaşım |
| **`unsafe` ham işaretçiler** | FFI, özel veri yapıları, tahsis ediciler | Denetlenmemiş; UB riski | Son çare; gerekçe zorunlu |

Bu tabloda **GC yoktur**. "Döngüsel grafik" ihtiyacı iki araçla karşılanır: `Shared`+`Weak` (düğüm düğüm sahiplik) veya `region`/`Arena` (toplu sahiplik). İkisi de öngörülebilir maliyetlidir.

### 6.3 Değer semantiği ve parametre modları

```cnt
var a = [1, 2, 3]
var b = a            // O(1): aynı tampon paylaşılır (copy-on-write)
b.push(4)            // burada kopyalanır; a hâlâ [1, 2, 3]
```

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

Kurallar:

- **Atama kopyadır** (CoW sayesinde ucuz). Değiştirilebilir bir değeri iki yerde tutmak istiyorsan ya kopyalayacaksın ya `Shared<T>`/`Mutex<T>` kullanacaksın.
- **`drop` deterministiktir:** Kapsam bitince, taşınan değerlerin sahibi olan kapsam bitince bellek serbest kalır. Dosya, soket gibi kaynaklar `Drop` arayüzünü uygulayan türlerle (RAII) güvenle kapatılır.
- **`let` parametresi ödünçtür:** Kopya yoktur; fonksiyon içinde değiştirilemez, saklanamaz (kaçamaz).
- **`inout` dışlayıcıdır:** Çağrı süresince değere başka erişim yoktur; veri yarışı bu kuraldan doğar.
- **`sink` taşır:** Sahiplik devredilir; eski değişken derleyici tarafından "taşındı" olarak işaretlenir.

### 6.4 Ömürler: yazmadan güvenlik

Cantle'de **ömür (lifetime) parametresi yazılmaz.** Derleyici her ödüncün "bölgesini" (borrow region) çıkarır ve şu kuralı denetler: *bir ödünç, ödünç aldığı değerden daha uzun yaşayamaz.*

```cnt
fn nokta_uret() -> Nokta {
    let p = Nokta(x: 1.0, y: 2.0)
    p            // değer döndürülür: kopya/taşıma, sorun yok
}

fn ilk_nokta(n: let List<Nokta>) -> Nokta {
    n[0]         // n[i] bir kopyadır; ödünç dönmez
}
```

Ödünç döndürmek de mümkündür; derleyici ödüncü parametreye bağlar ve çağıran tarafta ömrünü denetler. Gerçek bir kaçış (escape) hatası ise şöyle görünür:

```cnt
fn yerel_referans() -> let Nokta {
    let p = Nokta(x: 1.0, y: 2.0)
    p            // HATA: p bu fonksiyonun kapsamı bitince yok olacak
}
```

```
hata[E0310]: `p` ödünç olarak döndürülemez; kapsamından daha uzun yaşıyor
  --> src/main.cnt:3:5
   |
 3 |     p
   |     ^ `p` bu kapsamın sonunda yok edilecek
   |
yardım: değeri kopyalayarak döndür (`p.clone()`) ya da `p`'yi kapsamın dışında tanımla
```

Liste gibi kaplar da 0.2'deki `region` ile değerlerin sahibi olur; bir kaba yalnızca `sink` (taşıma) veya kopya yoluyla eleman konur, ödünç konamaz. 0.3'te bir `inout` parametresinin alanını ödünç olarak döndüren erişimciler (projeksiyon kurallarıyla) eklenecek; 0.1'de erişimciler değer döndürür ya da `inout` doğrudan kullanılır.

Derleyici ömür çıkarımında zorlanırsa **ömür sözdizimi yazdırmaz**; kodun yapısını değiştirmeyi önerir: değeri taşı (`sink`), kopyala, `Shared<T>` kullan veya bir `region`'a taşı. Bu, Rust'ın en çok şikâyet edilen "ömür cebri"ni (lifetime gymnastics) ortadan kaldırmayı hedefler. (Bunun her durumda mümkün olmadığı dürüstçe kabul edilir; bkz. 6.8.)

### 6.5 Döngüsel ve paylaşımlı grafikler

**Yol A: `Shared<T>` + `Weak<T>` (referans sayımı).** `Shared<T>` paylaşılan, **değişmez** bir sahipliktir; `clone()` atomik sayacı artırır. Döngüyü `Weak<T>` kırar (sahiplik vermez; `upgrade()` ile `Option<Shared<T>>` döner).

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

fn main() {
    let kok = agac_kur()
    for c in kok.cocuklar {
        if let Some(e) = c.ebeveyn.upgrade() {
            print("{c.ad} → {e.ad}")
        }
    }
}
```

- `Shared<T>` değişmezdir: paylaşılan veriyi değiştirmek istersen `Shared<Mutex<T>>` (çok iş parçacıklı) veya `Shared<Cell<T>>` (tek iş parçacıklı, 0.3) kullanılır.
- `Weak` unutulursa döngü sızar; derleyici bunu yakalayamaz. Bu, referans sayımının bilinen bedelidir ve `cantle lint` "döngü şüphesi" uyarısıyla hafifletilir.
- Atomik sayaç maliyeti vardır (birkaç ns); sıcak döngüde `Shared::clone` çağırmak `@noalloc`'u da ihlal eder (tahsis yok ama atomik işlem var; `@noalloc` yalnızca heap tahsisini yasaklar, atomik işlemi yasaklamaz).

**Yol B: `region` / `Arena<T>` (toplu sahiplik).** Döngüsel grafiklerin en hızlı ve en öngörülebilir yolu: hepsi tek bir bölgede yaşar, blok bitince tek hamlede silinir. Düğümler arası bağlar ya `inout`/`let` ödünçlerle ya da **jenerasyonlu tutamaçlarla** (`Id<T>`) kurulur.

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

`Id<T>` (jenerasyonlu tutamaç), silinen bir düğüme erişimi çalışma zamanında `Option` ile güvenli kılar (Vale'nin generational references fikrinin sade, kütüphane düzeyinde bir uygulaması). Bu, **Cantle UI'ın ağaç yapısı ve oyun ECS'si için de temel araçtır**: GC'siz, önbellek dostu, deterministik.

**Yol C: `Box<T>` (özyinelemeli türler).**

```cnt
enum Liste {
    Bos,
    Dugum(deger: Int, sonraki: Box<Liste>),
}
```

### 6.6 `@noalloc`: sıcak yol garantisi

`@noalloc` özniteliği, bir fonksiyonun (ve çağırdıklarının) **heap tahsisi yapamayacağını** derleyiciye kanıtlatır. İçinde `Box::new`, `Shared::new`, büyüyen `List`, `String` birleştirme, `region.alloc` veya tahsis eden bir fonksiyon çağrısı olamaz. Bu, oyun döngüsü, ses, fizik, çekirdek döngüler ve GPU çekirdekleri için "gerçek zamanlı" garanti demektir.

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

```
hata[E0421]: `@noalloc` fonksiyonu heap tahsisi yapamaz
  --> oyun/kare.cnt:8:13
   |
 8 |     let l = [1, 2, 3]
   |             ^^^^^^^^^ `List<Int>` tamponu heap'te ayırır
   |
yardım: `Array<Int, 3>` (sabit boyut, stack'te) kullan ya da `@noalloc`'u kaldır
```

- `@noalloc` fonksiyonlar panikleyebilir (panik ayırma gerektirmez; süreç sonlanır). `@no_panic` ayrı bir öznitelik olarak 0.5'te gelir.
- Generik `@noalloc` fonksiyonlar tüm somutlaşmalarında tahsissiz olmalıdır; aksi hâlde derleme hatası.
- `@noalloc`, `region` tahsisini de yasaklar (bölge de sonuçta heap'tir); bölgeyi çağıran fonksiyon `@noalloc` olamaz, ama bölge içindeki kod tahsissizse (yalnızca okuma/hesap) olabilir.

### 6.7 `unsafe`

- Ham işaretçiler (`*T`, `*mut T`), `transmute`, FFI çağrıları, özel tahsis ediciler yalnızca `unsafe` bloğunda.
- Her `unsafe` bloğu gerekçe yorumu ister; lint denetler.
- **Cantle Miri** (0.3): `unsafe` kodun tanımsız davranışını çalışma zamanında yakalayan yorumlayıcı (Rust Miri'nin eşdeğeri); `unsafe` içeren her kütüphane CI'da Miri'den geçmek zorundadır.
- Standart kütüphane `unsafe`'i içeride kullanır, dışarıya güvenli API sunar; ekosistemde `unsafe` kullanan paketlerin oranı hedef olarak %5'in altındadır.

### 6.8 Bu model neyi çözer, neyi çözmez

**Çözer:** (1) Sıfır GC duraklaması; gerçek zamanlı kare bütçesi. (2) Deterministik bellek ve kaynak yönetimi (`drop`). (3) Küçük çalışma zamanı; wasm, gömülü ve GPU çekirdeklerinde rahatlık. (4) Döngüsel grafikler (Shared/Weak veya arena). (5) Çoğu kodda ömür/ödünç yazmamak. (6) `@noalloc` ile kanıtlanmış sıcak yollar.

**Çözmez / bedeli:** (1) Döngüsel grafiklerde tasarım disiplini gerekir (`Weak` ya da arena + `Id`). (2) Paylaşılan değiştirilebilir durum `Mutex`/`Cell`/aktör ister. (3) Ödünç denetimi sınırlarda (`inout`, `sink`, `region`, ödünç saklayan kaplar) hâlâ vardır ve bazen kodu yeniden yazdırır. (4) `Shared<T>`'ın atomik maliyeti ve `Weak` sızıntı riski. (5) Öğrenme eğrisi Rust'tan düşük, Java/Python'dan yüksektir. (6) "Rust'ın yazım yükünü azaltma" iddiası **kanıtlanmalıdır**: plan, 0.2'de bir "ergonomi çalışması" öngörür — aynı 10 programı Rust ve Cantle ile yazıp satır sayısı, ödünç/ömür anotasyonu sayısı, ilk derleme hatası sayısı ve düzeltme süresini ölçmek. Sonuç kötüyse tasarım (ör. `region` sözdizimi) revize edilir.

**Dürüst iddia:** "Rust'ın hızı, Rust'ın yazım yükünün büyük kısmı olmadan; GC hiç yok." "Rust'ı yazmak zahmetsiz" değil.

---

## 7. Tür sistemi ve efektler

### 7.1 Türler

| Kategori | Türler |
|---|---|
| Sayılar | `Int` (i64), `Int8/16/32/64`, `UInt8/16/32/64`, `Float` (f64), `Float32` |
| Diğer ilkel | `Bool`, `Char` (Unicode skaler değeri), `()` (birim), `Never` |
| Metin | `String` (UTF-8, değişmez değer), `StringBuilder` (değiştirilebilir tampon) |
| Koleksiyonlar | `List<T>`, `Array<T, N>` (sabit boyut, const generic), `Map<K, V>`, `Set<T>`, `(A, B)` demet |
| Seçenek/Sonuç | `Option<T>`, `Result<T, E>` |
| Sahiplik | `Box<T>`, `Shared<T>`, `Weak<T>`, `Id<T>` (arena tutamacı) |
| Sayısal | `Tensor<Dtype, [Boyutlar]>`, `Matrix<Dtype, M, N>` (tensörün kısaltması) |
| Fonksiyon | `(A, B) -> C`, `(A) -> B with async` |
| Soyut | `any Arayüz` (0.2), `impl Arayüz` parametreleri (0.3) |
| Kaçış kapısı | `*T`, `*mut T` (yalnızca `unsafe`), `CStr`, `c_int`... (FFI) |

### 7.2 Çıkarım, generikler, kısıtlar

- **Çıkarım lokaldir:** Bir fonksiyonun gövdesi içinde değişken tipleri çıkarılır; imzalar açık yazılır. Bu, hem hızlı derleme hem artımlı derleme (imza değişmedikçe bağımlılar yeniden derlenmez) hem de okunabilirlik sağlar.
- **Generikler monomorfize edilir:** `List<Int>` ile `List<String>` ayrı kod üretir; hız sıfır maliyetlidir, ikili boyut biraz büyür (derleyici paylaştırma yapar).
- **Kısıtlar:** `T: Alan + Show`; sayısal kısıtlar (`Num`, `Ord`, `Eq`, `Hash`, `Show`, `Default`, `Iterable`, `Send`, `Sync`) standart kütüphanede arayüz olarak tanımlıdır.
- **Const generics:** `Array<T, N>`, `Tensor<Float32, [M, K]>`; boyutlar derleme zamanı sabitidir, `M` gibi harfler generik parametredir.
- **İlişkili tipler (0.3):** `interface Iterator { type Item; fn next(inout self) -> Option<Item> }`.
- **Kapsayıcılık denetimi:** `match` kapsayıcı; `@must_use` sonuçlar denetlenir; taşma denetimi debug modunda açıktır.

### 7.3 Efektler: maliyeti imzada göstermek

Cantle'de bazı yetenekler **efekt** olarak imzada görünür. Amaç "püritenlik" değil, **maliyetin ve kısıtın görünürlüğü**dür:

- `async` — fonksiyon askıya alınabilir (`await` içerir).
- `grad` — fonksiyon türevlenebilir işlemlerden oluşur; `grad(f)` ile türevi alınabilir (Bölüm 9).
- `io` — (0.5'te değerlendirilecek) dosya/ağ gibi dış dünya erişimi; test edilebilirlik için.

```cnt
fn kaydet(yol: String, veri: List<u8>) -> Result<(), FsError> with io {
    ...
}

fn egitim_kaybi<B: Nat>(model: Net, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Float32 with grad {
    ...
}
```

Kurallar:

- Efektler **çıkarılır ve yazılır**: `async` bir fonksiyonu çağıran fonksiyon da `async` olur; bunu elle yazmak zorunda değilsin, araç imzada gösterir. Genel (public) API'lerde açıkça yazmak zorunludur (sözleşme okunabilirliği).
- **0.1'de efekt yoktur.** `async` 0.3'te, `grad` 0.4'te (AI fazıyla), `io` değerlendirmesi 0.5'te gelir. Bu sıralama bilinçlidir: efekt sistemi, tür sisteminin en pahalı ve en çok tartışılan parçasıdır; dilin çekirdeği oturmadan eklenmez.
- `@noalloc` bir efekt değil, **öznitelik**tir; çünkü o bir "yetenek" değil, derleyiciye kanıtlanan bir kısıttır. Bu ayrım bilinçlidir: efektler "ne yapabilirsin", öznitelikler "neyi yapamayacağını kanıtlıyorsun"dur.

### 7.4 `unsafe` ve tanımsız davranış

- Güvenli alt küme (safe subset) tanımsız davranış içermez: taşma denetimi, sınır denetimi (debug'da; release'de kanıtlanmışsa kaldırılır), veri yarışı yok, ömür ihlali yok, çift serbest bırakma yok.
- `unsafe` blokları: ham işaretçi, `transmute`, FFI çağrıları, tahsis edici API'leri.
- **Cantle Miri:** `unsafe` kodun tanımsız davranışını çalışma zamanında yakalayan yorumlayıcı; 0.3'te gelir, `unsafe` ekosistemi için zorunlu test aracıdır.
- Sözleşmeler: `requires` / `ensures` (0.5+) ve `invariant`; hata ayıklamada denetlenir, `--release` ile kapatılır.

---

## 8. Eşzamanlılık ve paralellik

### 8.1 Model: paylaşmak yerine mesajlaşmak, yapılandırılmış görevler

Cantle'nin eşzamanlılık modeli üç parçadan oluşur ve hepsi 0.3'te gelir (0.1 tek iş parçacıklıdır):

1. **Hafif görevler (task) + `async`/`await`:** Go'nun goroutine'leri gibi M:N zamanlayıcı; `async fn` çağrısı görev başlatır, `await` sonucu bekler.
2. **Aktörler:** Paylaşılan değiştirilebilir durum yoktur; durum bir aktörün içindedir ve yalnızca mesajlarla erişilir. Aktör başına FIFO mesaj sırası vardır.
3. **Yapılandırılmış eşzamanlılık:** Görevler bir kapsamdan kaçamaz; kapsam bitmeden tüm görevler biter veya iptal edilir. `Task.all`, `Task.race`, `Task.any` yardımcıları.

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

### 8.2 Veri yarışı neden olamaz?

- Aktörler arasında geçen her değer **`Send`** olmalıdır: ya değer türlerinden oluşan derin bir kopya (taşınır), ya `Box<T>` (sahiplik devredilir), ya da `Shared<T>` (değişmez, atomik sayaçlı). Ham işaretçiler ve `Mutex` gibi türler `Send` değildir; `Mutex<T>` `Sync`'tir ve `Shared<Mutex<T>>` ile paylaşılır.
- Bir aktörün iç durumuna dışarıdan erişilemez; aktör metotları mesajdır. Böylece "iki iş parçacığı aynı anda aynı veriyi değiştirir" durumu oluşamaz.
- Derleyici bu kuralları `Send`/`Sync` kısıtlarıyla denetler: `fn gonder<T: Send>(x: T)`.

Pony'nin referans yetenekleri (reference capabilities) sisteminin tamamı alınmaz; onun yerine **üç kavram** öğretilir: kopyala (değer), devret (`Box`/`sink`), paylaş (`Shared`, değişmez). Pony'nin dersi şudur: kanıtlanabilir veri yarışsızlığı mümkündür, ama yetenek sisteminin karmaşıklığı benimsenmeyi öldürür. Cantle ayrıca **GC'sizdir**: aktör başına ayrı bir çöp toplayıcı yığını yoktur; aktörün sahip olduğu değerler kapsamla yıkılır, paylaşılanlar `Shared`'tır.

### 8.3 Yapılandırılmış eşzamanlılık ve iptal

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

- **İptal (cancellation):** Kapsam dışına çıkan görev olmadığı için iptal otomatik yayılır; `await` noktalarında iptal denetlenir.
- **Engelleyen çağrılar:** `block { ... }` bloğu içindeki senkron GÇ çağrıları ayrı bir iş parçacığına taşınır; zamanlayıcı bloke olmaz.
- **Determinizm testi:** `@deterministic` test zamanlayıcısı (0.5) mesaj sıralarını tohumla belirler ve hataları tekrar üretilebilir kılar (Vale'nin "perfect replayability" hedefinin mütevazı bir sürümü).

### 8.4 Async renk sorunu

Klasik async/await dillerinde bir fonksiyon "sync" ya da "async" olur ve bu bulaşıcıdır (function coloring). Cantle'de `async` bir **efekt**tir: çıkarılır, çağıranı otomatik `async` yapar, sync fonksiyonlar her yerden çağrılabilir kalır. Yani renk vardır ama **elle boyanmaz**; araç gösterir. Bu, Hylo'nun "no function coloring" hedefinin pratik bir yaklaşımıdır; bedeli, async'in çağrı grafiğinde görünür olması ve bazı optimizasyonların (ör. bölgelerle etkileşim) daha dikkatli tasarlanmasıdır.

---

## 9. Yapay zeka ve GPU desteği

### 9.1 Cantle'nin AI'daki yeri (dürüst konumlandırma)

AI araştırması bugün Python'un (PyTorch, JAX, Hugging Face) ve CUDA'nın elindedir; bu, on yılların ekosistemidir ve Cantle bunu "yenmeye" kalkmaz. Cantle'nin AI'daki değer önerisi dört başlıktır:

1. **Biçim güvenliği:** Tensör boyutları türün parçasıdır; `[128, 784] × [784, 10]` derleme zamanında denetlenir; yanlış boyutlu matris çarpımı çalışma zamanında değil, derlemede patlar.
2. **Türev bir efekt:** `with grad` fonksiyonlar yalnızca türevlenebilir işlemler içerir; `grad(f)` geri yayılımı üretir; türevlenemez bir işlem (`print`, rastgelelik, global mutasyon) derleyici tarafından reddedilir.
3. **Sıfır maliyetli çekirdekler:** GC yok, `@noalloc`, SIMD, önbellek dostu düzen, GPU çekirdekleri; "mikro işlemlerde hız" (C++'ın üstün olduğu alan) dilin tasarımına gömülüdür.
4. **Dağıtım:** AOT ile tek ikili: sunucu, edge, wasm, masaüstü, mobil; Python çalışma zamanı olmadan model çalıştırma; PyTorch'a köprüyle eğitim.

**Hedef:** "AI araştırmasının dili" değil, **"AI'ın üretimde çalıştığı dil"** ve **"Python ekosistemiyle sıfır sürtünmeli köprü"**.

### 9.2 Tensörler ve biçim türleri

```cnt
let x: Tensor<Float32, [128, 784]> = Tensor.zeros()
let w: Tensor<Float32, [784, 10]>  = Tensor.randn(seed: 0)
let y = x.matmul(w)                 // Tensor<Float32, [128, 10]> — biçim derlemede denetlendi

// let z = x.matmul(x)              // HATA: [128, 784] × [128, 784] uyumsuz (E0501)
```

- **Veri tipleri (dtype):** `Float32`, `Float16`, `BFloat16`, `Float8` (0.5), `Int8`, `Int32`, `Int64`, `Bool`.
- **Biçimler:** sabit boyutlar `[128, 784]`; sembolik boyutlar `B` (generik `B: Nat`); dinamik boyutlar `?` (çalışma zamanı denetimi). Tensörler **görünüm (view)** ve **sahip (owned)** ayrımı yapar: `TensorView<Float32, [M, N]>` kopyasız dilimdir.
- **Cihaz:** `Tensor<Float32, [M, N], Gpu>` (0.4) veya çalışma zamanında `x.to(Gpu(0))`. Cihaz, türde taşınır; CPU↔GPU kopyası açıkça yazılır.
- **Bellek düzeni:** satır öncelikli (row-major) varsayılan; `Layout` parametresiyle (strided, NHWC) 0.5'te.

### 9.3 Otomatik türev: `grad` efekti

```cnt
fn kayip<B: Nat>(model: Net, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Float32 with grad {
    let logits = model.forward(x)          // [B, 10]
    cross_entropy(logits, y)
}

fn egit() {
    var model = Net.init(seed: 42)
    let opt = Adam.new(&model, lr: 1e-3)

    for adim in 0..<2000 {
        let (xb, yb) = mnist.next_batch(64)
        let (k, grads) = grad(kayip)(model, xb, yb)   // ileri + geri yayılım
        opt.step(&model, grads)
        if adim % 100 == 0 { print("adım {adim}: kayıp {k}") }
    }
}
```

- `with grad` efektinin denetimi: fonksiyon içinde yalnızca türevlenebilir işlemler (tensör aritmetiği, `matmul`, `relu`, `softmax`, `cross_entropy`...) ve saf kontrol akışı olabilir. `print`, dosya, rastgelelik, `unsafe` yoktur.
- `grad(f)` geri yayılım modunda (reverse-mode) türevi üretir; `grad(grad(f))` (Hessian) 0.5'te.
- **Özel türev:** `@derivative(of: fn)` ile bir fonksiyonun türevi elle yazılabilir (yeni bir aktivasyon, sayısal kararlılık için).
- **Çıkarım (inference) modu:** `@no_grad` bloğu gradyan kaydını kapatır; bellek tasarrufu ve hız.

### 9.4 Mikro işlemlerde hız: C++'ın yaptığı şeyi dilin içine koymak

"Yapay zeka yapılırken mikro işlemlerde hız" dediğin şey, büyük ölçüde şu beş tekniğin toplamıdır; Cantle hepsini birinci sınıf yapar:

| Teknik | C++'ta nasıl yapılır | Cantle'de nasıl |
|---|---|---|
| Gizli tahsis olmaması | `std::vector` rezervasyonu, allocator seçimi, dikkatli kod | `@noalloc` derleyici doğrulaması; `TensorView` kopyasız dilim; `with_capacity` |
| SIMD / vektörleştirme | intrinsics, derleyici otomatik vektörleştirmesi | `@simd` özniteliği, `Vec4<f32>` taşınabilir vektör tipleri, `std.simd` intrinsics, LLVM otomatik vektörleştirme |
| Önbellek dostu düzen | AoS→SoA, tiling, blocking | `Layout` parametresi, ECS'de yapısal diziler, `@tile` döngü ipuçları (0.5) |
| Döngü kontrolü | `#pragma unroll`, `[[likely]]`, manuel açma | `@unroll`, `@inline(always)`, `@prefetch`, `@likely` |
| Çalışma zamanı yükü yok | GC yok, sanal çağrı yok, istisna yok | GC yok (temelden), statik dağıtım, `Result` (sıfır maliyetli), safetpoint yok → döngü optimizasyonları serbest |

Bu son madde az bilinir ama kritiktir: GC'li dillerde derleyici, döngünün içine GC safet noktası (safepoint) koymak zorunda kalabilir; bu, bazı vektörleştirme ve kayıt (register) optimizasyonlarını engeller. Cantle'de GC olmadığı için sıcak döngü **tamamen saf makine kodu** olarak derlenir.

```cnt
@noalloc
@simd
fn saxpy(a: Float32, x: TensorView<Float32, [N]>, y: inout TensorView<Float32, [N]>) {
    for i in 0..<N {
        y[i] = a * x[i] + y[i]
    }
}
```

### 9.5 GPU çekirdekleri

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

- **İlk GPU hedefi (0.4):** SPIR-V compute (Vulkan, WebGPU; Metal'e MoltenVK/çeviri ile). Tek çekirdek kodu Vulkan + WebGPU + (dolaylı) Metal'de çalışır.
- **CUDA/HIP (0.5):** NVIDIA/AMD ekosistemi için ayrı arka uç; CUDA'nın kütüphane ekosistemi (cuBLAS, cuDNN, NCCL) FFI ile köprülenir (Bölüm 16).
- **Strateji:** Önce **vendor kütüphanelerini köprüle** (cuBLAS, Metal Performance Shaders, oneDNN), sonra kendi çekirdeklerini yaz. "Sıfırdan BLAS yazmak" değil, "doğru yerde kendi çekirdeğini yazmak".
- **Bellek modeli:** `Tensor` sahibi/cihazı belli; `x.to(Gpu(0))` açık kopya; `@gpu` fonksiyonlar içinde ham işaretçi yok, yalnızca tensör görünümleri.
- **Doğrulama:** `@gpu` fonksiyonlar CPU'da da derlenip çalıştırılabilir (yorumlayıcı/CPU arka uç); böylece GPU çekirdekleri birim test edilir.

### 9.6 AI kütüphanesi (`cantle-ml`)

Resmi paket, 0.4'te başlar:

- **Çekirdek:** `Tensor`, biçim işlemleri (reshape, broadcast, transpose), `matmul`, `conv2d`, `softmax`, `layer_norm`, `attention`.
- **Sinir ağları:** `Linear`, `Conv2d`, `LayerNorm`, `Embedding`, `MultiHeadAttention`, `TransformerBlock`.
- **Optimizasyon:** `SGD`, `Adam`, `AdamW`, öğrenme oranı zamanlayıcıları, gradyan kırpma, birikimli gradyan (gradient accumulation).
- **Veri:** `Dataset`, `DataLoader` (çok iş parçacıklı ön yükleme), görüntü/ses/metin dönüşümleri.
- **Biçimler ve köprüler:** **ONNX** içe aktarma, **safetensors**, **GGUF** (llama.cpp biçimi) çıkarımı, **DLPack** ile PyTorch/JAX tensör paylaşımı (kopyasız).
- **Çıkarım:** nicemleme (int8, int4), KV önbelleği, örnekleme (top-k, top-p, sıcaklık), sürekli toplu çıkarım (continuous batching, 0.5).
- **Örnekler:** sıfırdan MLP (MNIST), küçük bir transformer dil modeli, LoRA ince ayarı, oyun içinde RL döngüsü, Python'suz model dağıtımı.

### 9.7 Sınırlar (dürüst)

- **Dağıtık eğitim** (NCCL, FSDP, tensor parallel) devasa bir iş; 1.0 kapsamında değil, 1.x.
- **Araştırma ekosistemi:** Yeni bir makale yayınlandığında referans uygulaması PyTorch'tadır; Cantle o kodu çağırabilir (köprü) ama "Cantle'de önce uygulanır" olmayacak.
- **CUDA'nın kilidi:** CUDA C++ kütüphaneleri ve sürücü modeli yıllardır yerleşik; Cantle CUDA'yı FFI ile çağırır, kendi CUDA arka ucu 0.5'te.
- **Kıyas:** PyTorch ile aynı doğruluk ve 0.8–1.2x hız hedefi, "her iş yükünde PyTorch'tan hızlı" değil.

---

## 10. Oyun motoru desteği

### 10.1 Hedef

Oyun, Cantle'nin "kastırmadan çalışma" iddiasının en iyi sınandığı yerdir: kare bütçesi (16.6 ms / 8.3 ms), GC duraklaması olmaması, derleme süresi (oyun geliştiricisi saniyede bir derler), sıcak yeniden yükleme (hot reload) ve düşük seviyeli bellek kontrolü. Cantle'nin oyun hikâyesi bir motor (Unity/Unreal/Godot rakibi) değil, **oyun yapmak için eksiksiz bir dil ve kütüphane katmanıdır**: ECS, render, ses, giriş, varlık (asset) işleme, editör (Cantle UI ile). Motora ihtiyaç duyanlar Cantle'nin üstünde kendi motorlarını yazar.

### 10.2 ECS ve kare döngüsü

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

fn main() {
    var dunya = World.new()
    dunya.spawn(Position(x: 0.0, y: 0.0), Velocity(x: 1.0, y: 0.5))

    var pencere = Window.new("Cantle Oyun", 1280, 720)
    while !pencere.kapali() {
        let dt = pencere.kare_suresi()
        hareket(&dunya, dt)          // @noalloc: tahsis yok, kare süresi öngörülebilir
        pencere.ciz(&dunya)
    }
}
```

- **Depolama:** ECS arketip (archetype) tabanlı; bileşenler yapısal dizilerde (SoA) tutulur, `query` önbellek dostu dilimler döndürür; `@noalloc`.
- **Kimlikler:** `Entity` jenerasyonlu bir tutamaçtır (silinen varlığa erişim güvenli); `region`/arena ile sahne verisi kare sonunda veya sahne sonunda toplu serbest bırakılabilir.
- **Zamanlayıcı:** sistemler (systems) açık bir çizelgeyle (schedule) çalışır; sabit adımlı (fixed timestep) fizik + değişken adımlı render.

### 10.3 Sıcak yeniden yükleme (hot reload)

```cnt
@hot
fn oyuncu_guncelle(dunya: inout World, dt: Float) {
    for (p, v, g) in dunya.query(inout Position, inout Velocity, let Oyuncu) {
        if g.sag { v.x = 200.0 }
        if g.sol { v.x = -200.0 }
    }
}
```

`@hot` fonksiyonlar ayrı bir dinamik kütüphaneye derlenir; dosya kaydedilince derleyici artımlı olarak yeniden derler ve oyun içi durumu (veri `World`'te yaşar) koruyarak kodu değiştirir. Sınır ABI'si dardır: `@hot` fonksiyonların imzaları yalnızca ilkel türler, `@repr(c)` struct'lar ve `World` gibi tutamaçlar kullanabilir. Bu, Rust oyun topluluğunda kanıtlanmış (hot-reload için dinamik kütüphane) bir tekniğin dile gömülmesidir.

### 10.4 Render, ses, fizik, varlıklar

- **2D render (0.6):** Cantle UI'ın GPU katmanı üzerine sprite toplu çizim (batching), doku atlası, kamera, parçacık sistemi, tilemap, yazı.
- **3D render (0.7):** `cantle-gfx` (WebGPU/wgpu-native) üzerine PBR boru hattı, gölge, model yükleme (glTF), animasyon (iskelet); başlangıçta küçük, "basit ama doğru".
- **Ses:** başlangıçta `miniaudio` (tek başlık C kütüphanesi) FFI ile; sonra kendi miksleyicisi.
- **Fizik:** 2D'de `Box2D` C ABI köprüsü; 3D'de `Jolt` (C++ → C ABI) köprüsü; kendi basit çarpışma katmanı 0.6.
- **Varlıklar:** `cantle asset` komutu: doku sıkıştırma (BCn/ETC2), font atlası, ses kodlama, paketleme; varlık boru hattı derleme zamanında çalışır, çalışma zamanı hafif kalır.
- **Editör (0.7):** Cantle UI ile sahne editörü; "kendi ekmeğini yeme" (dogfooding) stratejisinin parçası.

### 10.5 Dürüst sınırlar

Unity, Unreal ve Godot milyonlarca satırlık, on yıllık ekosistemlerdir. Cantle'nin oyun nişi: **kod öncelikli (code-first), hızlı derlenen, sıcak yeniden yüklemeli, 2D ve indie/AA araç geliştirme**. "Unreal'ı yenmek" 1.0'ın konusu değildir; "Godot kadar iyi bir 2D motoru, tek dille ve GC'siz" 0.7 hedefidir.

---

## 11. Web, uygulama ve yerel platformlar: Windows, macOS, Linux ve terminal CLI

### 11.1 Yerel hedefler: tek ikili, sıfır çalışma zamanı bağımlılığı

Cantle **yerelde çalışır**: derlenen program bir sanal makinede değil, doğrudan işlemcinin üzerinde çalışan bir yerel ikilidir (native executable). "Cantle çalışma zamanı" küçük bir destek kütüphanesidir (panik, geri izleme, bellek ayırıcı, iş parçacığı başlatma, zamanlayıcı); ikiliye statik olarak bağlanır. Python gibi bir yorumlayıcı, JVM gibi bir makine, Node gibi bir olay döngüsü **gerekmez**.

| Hedef | Durum | Not |
|---|---|---|
| `x86_64-pc-windows-msvc` | **Tier 1 (0.1)** | MSVC ABI'siyle uyumlu FFI; kurulum: MSI/MSIX, winget, Scoop |
| `x86_64-apple-darwin` | **Tier 1 (0.1)** | Universal ikili (x86_64 + arm64), imzalama/notarization rehberi |
| `aarch64-apple-darwin` | **Tier 1 (0.1)** | Apple Silicon |
| `x86_64-unknown-linux-gnu` | **Tier 1 (0.1)** | glibc tabanı; .deb/.rpm/AppImage/tarball |
| `x86_64-unknown-linux-musl` | **Tier 1 (0.1)** | Tamamen statik ikili (konteyner, gömülü) |
| `aarch64-unknown-linux-gnu` | Tier 2 (0.2) | ARM sunucu, Raspberry Pi |
| `wasm32-wasi` | Tier 2 (0.2) | Edge/sunucusuz (Cloudflare Workers, Deno, Fastly) |
| `wasm32-web` | Tier 2 (0.2) | Tarayıcı (WebAssembly + JS glue) |
| `aarch64-linux-android`, `aarch64-apple-ios` | Tier 3 (0.7+) | Cantle UI mobil arka uçlarıyla birlikte |

- **Çapraz derleme (cross-compilation) yerleşiktir:** `cantle build --target x86_64-pc-windows-msvc` Linux'ta da çalışır; bağlayıcı (linker) ve hedef kütüphaneler `cantleup target add` ile kurulur.
- **Başlangıç ve boyut:** Merhaba dünya < 2 ms başlangıç, < 1 MB statik ikili (hedef); "hızlı açılan CLI aracı" Cantle'nin vitrinidir.
- **Windows ayrıntıları:** PE/COFF, `extern "system"` çağrı kuralı, UTF-16 ↔ UTF-8 dönüşümü standart kütüphanede, uzun yol desteği, konsol UTF-8 ayarı, COM köprüsü 0.6+.
- **macOS ayrıntıları:** universal ikili, `codesign`/`notarytool` adımları `cantle bundle` ile otomatikleşir; App Sandbox rehberi.
- **Linux ayrıntıları:** glibc 2.28 tabanı, statik musl seçeneği, systemd'ye bağımlılık yok.

### 11.2 Terminal CLI: birinci sınıf vatandaş

`cantle` tek bir ikilidir ve derleyici, paket yöneticisi, biçimlendirici, linter, test/benchmark çalıştırıcı, LSP sunucusu, REPL, dokümantasyon üretici, profiler ve hata ayıklayıcı ön yüzünü içerir. Hedef kitle "terminalde yaşayan geliştirici"dir.

| Komut | Ne yapar |
|---|---|
| `cantle new <ad>` | Yeni proje iskeleti (ikili, kütüphane, web, CLI, oyun şablonları) |
| `cantle init` | Var olan klasörü Cantle paketine çevirir |
| `cantle add <paket>` | Bağımlılık ekler (`--from pypi/npm/crates/...` yabancı kaynak, Bölüm 16) |
| `cantle build [--release] [--target ...]` | Derler; artımlı, paralel, önbellekli |
| `cantle run [--watch] [--stats]` | Derler ve çalıştırır; `--watch` dosya değişince yeniden çalıştırır; `--stats` tahsis/GC(sıfır)/süre raporu |
| `cantle test [--filter] [--coverage] [--fuzz]` | Testler; kapsam; fuzz hedefi |
| `cantle bench [--compare baseline]` | Benchmark; istatistik (medyan, p95, güven aralığı) |
| `cantle fmt [--check]` | Biçimlendirir (tek doğru biçim) |
| `cantle lint` | Lint (unsafe gerekçesi, kullanılmayan sonuç, döngü şüphesi...) |
| `cantle doc [--open]` | Dokümantasyon üretir (doc testleri dahil) |
| `cantle repl` | Etkileşimli REPL (Cranelift JIT) |
| `cantle lsp` | Dil sunucusu (editörler için) |
| `cantle dbg` | Hata ayıklayıcı (DAP; LLDB/GDB arka uçları) |
| `cantle profile` | Örneklemeli profiler, alev grafiği |
| `cantle publish` / `cantle audit` / `cantle update` | Kayıt defteri işlemleri; güvenlik denetimi; güncelleme |
| `cantle target add <hedef>` | Çapraz derleme hedefi kurar |
| `cantle tree` / `cantle why <paket>` | Bağımlılık ağacı; bir bağımlılığın neden geldiği |
| `cantle install <araç>` | Kayıt defterinden CLI aracı kurar (`~/.cantle/bin`) |

- **Betik çalıştırma:** `#!/usr/bin/env cantle` ile `.cnt` dosyaları doğrudan çalıştırılabilir; `cantle eval "1 + 2"` tek satırlık ifade değerlendirir; `cantle run` tek dosyayı derleyip çalıştırır (`go run` gibi).
- **Terminal dostu çıktı:** Renkli, hizalanmış tanılar; `--json` çıktısı (editör ve CI için); `--quiet`; ilerleme çubukları; `cantle help <konu>`; kılavuz sayfaları (man); kabuk tamamlama (bash, zsh, fish, PowerShell).
- **Çevrimdışı mod:** `--offline`; tüm bağımlılıklar `Cantle.lock` ve içerik-adresli önbellekle (`~/.cantle/cache`) yeniden üretilebilir.
- **TUI araçları:** `cantle-tui` paketi ile terminal arayüzlü uygulamalar (git istemcisi, sistem izleyici) Cantle ile yazılır; bu, "terminalde birinci sınıf" hedefinin ikinci ayağıdır.
- **Hız:** CLI başlangıcı < 30 ms; artımlı derleme hedefi < 1 s (küçük değişikliklerde).

### 11.3 Web hedefi

- **İstemci:** `cantle build --target wasm32-web` → WebAssembly + küçük, üretilmiş JS yapıştırıcı (glue). Çalışma zamanı yok; çıktı `wasm-opt` ile küçültülür (merhaba dünya < 100 KB hedefi). DOM erişimi `web.dom` (WebIDL'den üretilmiş tipli bağlar), olaylar, `fetch` (async), WebGL/WebGPU, WebAudio.
- **Sunucu:** `wasm32-wasi` ile edge/sunucusuz ortamlar (Cloudflare Workers, Deno Deploy, Fastly); ayrıca yerel sunucu ikilisi (`cantle-web` çerçevesi HTTP/1.1+HTTP/2, yönlendirme, form, streaming).
- **Tam yığın:** Resmi `cantle-web` çerçevesi (0.5): dosya tabanlı yönlendirme, sunucu fonksiyonları (RPC), formlar, SSR (`cantle build --ssr`), adalar (islands) mimarisi, varlık optimizasyonu. Dilin çekirdeği bu çerçeveye bağımlı değildir.
- **Neden rekabet edebilir?** Aynı dil ön yüz + arka yüz; tip güvenliği uçtan uca; GC'siz çalışma zamanı → düşük bellek, öngörülebilir gecikme; wasm boyutu küçük. **Dürüst risk:** JavaScript ekosistemi ve tarayıcı DOM'unun JS ile "aynı dil" olması; Cantle'nin JS ile köprüsü (Bölüm 16) bu yüzden kritiktir.

### 11.4 Uygulama hedefleri

- **Masaüstü uygulamalar:** Cantle UI + yerel ikili; tek dosya, küçük boyut, hızlı açılış. (Bölüm 12)
- **Mobil (0.7+):** iOS (UIKit/Swift köprüsü) ve Android (NDK/JNI köprüsü) üzerine Cantle UI arka uçları; başlangıçta "Cantle iş mantığı + yerel arayüz" (paylaşılan çekirdek), sonra Cantle UI ile tam arayüz.
- **CLI/TUI uygulamalar:** `std` + `cantle-tui`; dağıtım tek ikili.

---

## 12. Cantle UI: sıfırdan arayüz araç seti

### 12.1 Hedef ve "sıfırdan"ın dürüst tanımı

Cantle UI; **kendi API'si, kendi düzen (layout) motoru, kendi stil sistemi, kendi widget seti, kendi çizim (render) katmanı** olan, GPU üzerinde çalışan, GC'siz, 60/120 fps hedefleyen bir arayüz araç setidir. "Sıfırdan" şu anlama gelir: kullanıcının gördüğü ve yazdığı her şey bizim tasarımımızdır. Şu anlama gelmez: işletim sistemi pencereleme sistemini, metin şekillendirmeyi (HarfBuzz) veya GPU sürücülerini sıfırdan yazmak. İlk sürümde platform katmanı için **SDL3** (pencere, giriş, IME, pano), GPU için **wgpu-native** (WebGPU'nun C ABI'si; Vulkan/Metal/DX12/WebGPU), metin şekillendirme için **HarfBuzz** C kütüphaneleri kullanılır; kendi ince sarmalayıcılarımız (`cantle-ui-platform`, `cantle-gfx`, `cantle-ui-text`) bu C ABI'lerini güvenli Cantle API'sine çevirir. Kendi platform katmanımız (Win32/Cocoa/X11/Wayland) 0.2+ hedefidir.

**En yakın emsaller:** Slint (Rust, bildirimsel, GC'siz, gömülebilir), Dioxus ve Xilem (Rust, bildirimsel), egui (Rust, immediate mode), Flutter (Dart, GC'li, kendi render'ı) ve SwiftUI. Cantle UI, Flutter'ın ölçeğini hedefler, Slint/Dioxus'un GC'sizliğini ve Cantle'nin dil bütünlüğünü (arayüz DSL'i dilin sözdizimidir) miras alır.

### 12.2 GC'siz arayüz ağacı: en zor teknik parça

Arayüz ağaçları GC'ye "çok yatkın" veri yapılarıdır: ebeveyn → çocuk işaretçileri, çocuk → ebeveyn geri işaretçileri, olay geri çağrıları (kapanışlar), dinamik listeler. Dart/Flutter bunu GC ile çözer. Cantle GC kullanamaz; bu yüzden ağaç şöyle kurulur:

- **Arena + jenerasyonlu tutamaçlar:** Düğümler bir `Arena<Node>` içinde yaşar; dışarıya `Id<Node>` verilir. `Id`, indeks + jenerasyon taşır; silinmiş düğüme erişim `Option` döner (güvenli, UB yok, GC yok).
- **Ebeveyn işaretçisi `Id`'dir, referans değil:** Döngü olsa bile arena sahibidir; düğümler kare sonunda veya bileşen kaldırıldığında toplu temizlenir (serbest liste ile geri dönüşüm).
- **Sinyaller (signals) değer türüdür:** `Signal<Int>`, bir `SignalStore` içindeki bir `Id`'ye işaret eder; `view` bir kez çalışır, bağlamalar (binding) sinyale abone olur; sinyal değişince yalnızca ilgili düğüm yeniden boyanır/yerleşir. Sanal DOM (virtual DOM) karşılaştırması yoktur.
- **Kare içi geçici bellek:** Düzen ve çizim için gereken geçici vektörler `region kare { ... }` içinde tahsis edilir; kare sonunda tek hamlede silinir. Kararlı durumda (steady-state) çizim ve düzen yolları `@noalloc`'tur.
- **Kapanışlar:** Olay işleyicileri (`|| self.adet.update(|n| n + 1)`) bileşenin `Id`'sini ve sinyal tutamaçlarını yakalar; yaşam süresi ağaç yaşam süresine bağlıdır (arena).

Bu tasarım, GC'siz arayüzün bedelini taşır: düğüm oluşturma/silme daha "elle"dir, jenerasyon denetimi küçük bir maliyettir (bir karşılaştırma), ve kütüphane yazarları `Id` disiplinine uymalıdır. Karşılığında: **kare içinde sıfır GC duraklaması, öngörülebilir bellek, önbellek dostu düzen.**

### 12.3 Bildirimsel model ve kod

```cnt
use ui.*

struct Sayac {
    adet: Signal<Int> = signal(0)
}

impl Sayac {
    fn gorunum(self) -> Node {
        Column(gap: 12, padding: 16, style: .kart) {
            Text("Sayaç: {self.adet.value}", style: .baslik)
            Row(gap: 8) {
                Button("−", on_click: || self.adet.update(|n| n - 1))
                Button("+", on_click: || self.adet.update(|n| n + 1))
            }
        }
    }
}

fn main() {
    App.new("Sayaç").mount(Sayac()).run()
}
```

- `Column(gap: 12) { ... }` sözdizimi özel bir makro değildir: son parametresi kapanış olan fonksiyon çağrısıdır (trailing lambda). Dil, arayüz için özel sözdizimi eklemez.
- `style: .kart` gibi nokta kısaltmaları bağlamdan tür çıkarır (enum değeri).
- `Text("... {self.adet.value}")` enterpolasyonu sinyali okur ve otomatik abone olur (SolidJS'teki gibi ince taneli tepkisellik).

**Stil sistemi (tipli, CSS dizesi yok):**

```cnt
let kart = Style {
    background: theme.surface,
    radius: 12,
    shadow: Shadow(blur: 16, y: 4, alpha: 0.12),
    padding: EdgeInsets.all(16),
}
```

Tema belirteçleri (`theme.surface`, `theme.accent`, `theme.baslik`), koyu/açık tema, yüksek karşıtlık, azaltılmış hareket (reduced motion) tercihleri.

**Özel çizim (immediate-mode canvas, retained ağacın içinde):**

```cnt
Canvas(size: (240, 140), on_draw: |g| {
    g.clear(theme.background)
    g.line((12.0, 12.0), (228.0, 128.0), stroke: Stroke(width: 2, color: theme.accent))
})
```

### 12.4 Katmanlar ve sorumluluklar

| Katman | Sorumluluk | Bağımlılık |
|---|---|---|
| `cantle-ui-core` | Ağaç, düğümler, `Id`, sinyaller, olay yönlendirme, bileşen yaşam döngüsü | `std` |
| `cantle-ui-layout` | Kısıt tabanlı düzen: `Row`, `Column`, `Stack`, `Grid`, yoğunluk (intrinsic) ölçüm, metin ölçümü | core |
| `cantle-ui-text` | Metin şekillendirme (HarfBuzz köprüsü), font yükleme, glif atlası, satır kırma, BiDi, emoji | C ABI |
| `cantle-ui-render` | Çizim listesi (display list), SDF yuvarlak dikdörtgenler, gölge, gradyan, bulanıklık, kırpma, katmanlar, renk yönetimi | `cantle-gfx` |
| `cantle-gfx` | GPU soyutlaması: tampon, doku, boru hattı, komut kodlayıcı; ilk sürüm wgpu-native üzerinde | wgpu-native C ABI |
| `cantle-ui-platform` | Pencere, giriş, IME, pano, sürükle-bırak, menü, iletişim kutuları; ilk sürüm SDL3 üzerinde | SDL3 C ABI |
| `cantle-ui-widgets` | 25+ widget (aşağıda) | core, layout, render |
| `cantle-ui-a11y` | Anlamsal ağaç, ekran okuyucu köprüleri (UIA, NSAccessibility, AT-SPI), klavye gezinmesi | platform |
| `cantle-ui-devtools` | Canlı ağaç denetçisi, sinyal izleyici, düzen kutuları, kare profili, sıcak yeniden yükleme | core |
| `cantle-ui-web` | Web hedefi: WebGPU tuvali + erişilebilirlik/IME için gizli DOM katmanı | render, web |
| `cantle-ui-test` | Başsız (headless) test: altın görüntü karşılaştırması, düzen birim testleri, erişilebilirlik denetimleri | core |

### 12.5 Widget seti (0.1 hedefi: 25 widget)

`Text`, `RichText`, `Button`, `IconButton`, `TextInput`, `TextArea`, `Checkbox`, `Radio`, `Switch`, `Slider`, `Dropdown`, `List` (sanal kaydırma), `Table`, `Tabs`, `Dialog`, `Sheet`, `Menu`, `Tooltip`, `Toast`, `ProgressBar`, `Spinner`, `Image`, `Icon`, `Scroll`, `Canvas`, `Window`. 0.2: `SplitPane`, `Tree`, `DatePicker`, `ColorPicker`, `CommandPalette`, `DataGrid` (sıralama/filtre), `Chart`.

### 12.6 Platformlar, erişilebilirlik, geliştirici araçları

- **Masaüstü (0.1):** Windows, macOS, Linux; çoklu pencere, yerel menüler, sistem tepsisi, bildirimler, dosya iletişim kutuları, yüksek DPI, sürükle-bırak.
- **Web (0.2):** WebGPU tuvali; ekran okuyucular ve IME için gizli DOM; ileride (0.4) tam DOM çizici (SSR/SEO için).
- **Mobil (0.7+):** iOS/Android arka uçları.
- **Erişilebilirlik:** Anlamsal ağaç (rol, ad, değer, durum), klavye ile tam gezinme, odak halkaları, ekran okuyucu köprüleri, yüksek karşıtlık, azaltılmış hareket. Erişilebilirlik sonradan eklenen bir katman değil, düğüm modelinin parçasıdır (her widget anlamını bildirir).
- **Geliştirici araçları:** `cantle ui inspect` — çalışan uygulamanın ağacını, sinyallerini, düzen kutularını, stilini ve kare profilini canlı gösterir; `@hot` bileşenlerle durumu koruyarak sıcak yeniden yükleme; altın görüntü testleri CI'da.
- **Performans hedefleri:** 10 bin düğümlü ağaçta 60 fps (16.6 ms), 120 Hz ekranlarda 8.3 ms; kararlı durumda kare başına sıfır heap tahsisi (`@noalloc` düzen/çizim yolları); ilk kare < 100 ms.

### 12.7 Cantle UI neden dilin ayrılmaz parçası?

Cantle UI, Cantle'nin ilk büyük "kendi ekmeğini yeme" (dogfooding) projesidir ve dili şekillendirir: `region`/`Arena`/`Id` tasarımı, `@noalloc`, trailing lambda, `@hot`, kapanışların yaşam süreleri, `Signal<T>` gibi kütüphane türleri... hepsi UI ihtiyaçlarından doğar. Bu, dile "gerçek dünya" geri bildirimi verir; dil de UI'a sözdizimi, hız ve tek ikili dağıtım verir. **Dürüst uyarı:** UI araç seti, dilin kendisi kadar büyük bir iştir (Dart→Flutter 7 yıl); bu yüzden ayrı bir faz, ayrı bir ekip ve ayrı bir sürüm çizelgesi vardır (Bölüm 19).

---

## 13. Derleyici mimarisi

### 13.1 Derleyici hangi dille yazılır? — Rust kararı

**Öneri: derleyici Rust ile yazılır.** Gerekçeler:

- **Ekosistem:** `cargo`, `salsa` (artımlı sorgu motoru), `rowan` (kayıpsız sözdizimi ağacı), `tower-lsp`, `inkwell`/`llvm-sys` (LLVM bağları), `cranelift`, `wasmtime`, `unicode-*`, `rustc_apfloat` gibi derleyici yazımını aylar kazandıran olgun parçalar var.
- **Güvenlik ve hız:** Derleyici de bir program; bellek hataları derleyicide olursa kullanıcıya "yanlış derlenmiş program" olarak yansır. Rust, bu sınıf hataları ortadan kaldırır.
- **Katkıcı havuzu:** Sistem programlama yapabilen, Rust bilen geniş bir geliştirici kitlesi var; yeni bir dilin derleyicisine katkı için en düşük giriş bariyeri budur.
- **Araçlar:** `rustfmt`, `clippy`, `cargo test`, `cargo fuzz`, `cargo bench`; derleyicinin kendi test altyapısı da hazır.

**Bedeller ve karşı önlemler:** (1) Rust'ın derleme süresi uzundur → derleyiciyi küçük, bağımsız crate'lere böl; `salsa` ile artımlılık; `cargo check` döngüsü. (2) Ödünç denetleyicisiyle boğuşmamak için IR'ler **arena + indeks** tabanlı tasarlanır (`la_arena` tarzı; `&'a` ömürleri serpiştirilmez). (3) Roc'un Rust→Zig yeniden yazımı bir uyarıdır: sorun dil değil, **mimari** idi (monolitik, yavaş artımlılık). Cantle baştan sorgu tabanlı ve modüler kurgulanır.

**Kendi kendini derleme (self-hosting):** 1.0'ın hedefi değildir. Yol: 0.1'den itibaren standart kütüphane ve araçlar Cantle ile yazılır (dogfooding); 1.x'te "Cantle ile yazılmış Cantle derleyicisi" (stage 1) deneysel olarak eklenir; Rust derleyicisi (stage 0) referans olarak kalır. Self-hosting bir amaç değil, olgunluk göstergesidir; erken zorlanırsa hız keser.

### 13.2 Ardışık düzen (pipeline)

```
kaynak (.cnt)
   │
   ▼
lexer ──► parser (kayıpsız CST, hata kurtarma) ──► HIR (ad çözümleme, desugaring, modül grafiği)
   │
   ▼
tip denetimi + efekt denetimi + ödünç/bölge denetimi   (sorgu tabanlı, artımlı, paralel)
   │
   ▼
MIR (SSA, açık drop, bölge işaretleri, monomorfizasyon)
   │
   ▼
optimizasyonlar (inline, devirtualize, vektörleştirme, ölü kod, taşma/sınır denetimi eleme, const eval)
   │
   ├──► LLVM arka ucu (release; tüm yerel hedefler, wasm)
   ├──► Cranelift arka ucu (debug; JIT/REPL; hızlı derleme)
   └──► GPU arka ucu (0.4: SPIR-V; 0.5: CUDA/HIP)
   │
   ▼
bağlama (link) ──► yerel ikili / statik kütüphane / cdylib / wasm / Python eklentisi / Node eklentisi
```

| Crate | Sorumluluk |
|---|---|
| `cantle-lexer` | Belirteçleştirme, yorumlar ve doküman yorumları (`///`) |
| `cantle-parser` | Kayıpsız CST (rowan tarzı), hata kurtarma, `cantle-syntax` (tipli AST) |
| `cantle-hir` | Ad çözümleme, modül/paket grafiği, desugaring, tanım haritası (def map) |
| `cantle-types` | Çift yönlü yerel çıkarım, generikler, arayüzler, coherence, const generics |
| `cantle-borrow` | Ödünç/ömür çıkarımı ve denetimi, bölge (region) denetimi, `@noalloc` analizi |
| `cantle-effects` | Efekt çıkarımı ve denetimi (`async`, `grad`, `io`) |
| `cantle-mir` | SSA tabanlı orta düzey IR, drop elaboration, monomorfizasyon |
| `cantle-opt` | MIR optimizasyonları, sınır denetimi eleme, kaçış analizi (stack'te `Box`) |
| `cantle-const-eval` | `const fn`, dizi/tensör boyutları, derleme zamanı değerlendirme |
| `cantle-codegen-llvm` | LLVM IR üretimi, debug bilgisi (DWARF/PDB), LTO, PGO |
| `cantle-codegen-cranelift` | Hızlı debug derlemesi, REPL/JIT |
| `cantle-codegen-gpu` | SPIR-V (0.4), CUDA/HIP (0.5) |
| `cantle-rt` | Çalışma zamanı (Rust, C ABI): ayırıcı, panik/geri izleme, iş parçacığı, zamanlayıcı (0.3), profiler kancaları |
| `cantle-diagnostics` | Tanı kodları, açıklamalar, öneriler, renkli/JSON çıktı |
| `cantle-db` | `salsa` sorgu veritabanı: artımlı, önbellekli, iptal edilebilir |
| `cantle-cli` | `cantle` ikilisi (komutlar, yapılandırma, çıktı) |
| `cantle-lsp` | Dil sunucusu |
| `cantle-fmt`, `cantle-lint`, `cantle-doc` | Biçimlendirici, lint, dokümantasyon |
| `cantle-test`, `cantle-bench` | Test ve benchmark koşucuları |
| `cantle-bindgen` | C/C++/Rust/Python/JS köprü üreticileri (Bölüm 16) |
| `cantle-abi` | C ABI, `@repr(c)`, sembol görünürlüğü |

### 13.3 Artımlılık, paralellik, belirlenimlilik

- **Sorgu tabanlı (salsa):** Her analiz bir sorgudur (`parse(file)`, `type_of(fn)`, `mir_of(fn)`); girdi değişmezse sonuç önbellekten gelir. İmza değişmediyse bağımlı fonksiyonlar yeniden denetlenmez.
- **Fonksiyon düzeyinde paralellik:** Tip denetimi, ödünç denetimi ve kod üretimi bağımsız fonksiyonlar arasında `rayon` ile paralelleştirilir.
- **Belirlenimli çıktı:** Paralel derlemede bile tanı sırası, kod üretimi ve ikili çıktı deterministiktir (tekrarlanabilir derleme).
- **Hata kurtarma:** Parser hatalı kodda bile anlamlı CST üretir; editör deneyimi (LSP) bozulmaz; bir hatadan sonra onlarca yanlış hata yerine bir hataya odaklanılır.

### 13.4 Hata mesajları ve tanı kodları

Her tanı bir koddan (`E0xxx` hata, `W0xxx` uyarı, `L0xxx` lint) türetilir; `cantle --explain E0421` açıklamayı, örneği ve yanlış/doğru kodu gösterir. Tanılar üç parçalıdır: **ne oldu**, **neden oldu**, **ne yapabilirsin**. Hedef: Rust'ın tanı kalitesi; bunu 0.1'den itibaren "tanı testleri" (golden tests) ile sabitlemek.

### 13.5 Neden kendi arka ucunu yazmıyoruz?

LLVM, on beş yıllık optimizasyon, tüm mimariler, debug bilgisi, LTO/PGO ve olgun bir ekip demektir. Sıfırdan arka uç yazmak, dilin kendisinden daha uzun sürer. Cantle **LLVM** (release), **Cranelift** (debug/JIT) ve **SPIR-V/MLIR** (GPU) arka uçlarını kullanır; kendi arka ucumuz yoktur ve 1.0'a kadar olmayacaktır.

---

## 14. Araç zinciri: CLI, paket yöneticisi, LSP, biçimlendirici, hata ayıklayıcı, playground

CLI komutları Bölüm 11.2'de tablolandı. Bu bölüm araçların içeriğini anlatır.

### 14.1 Paket yöneticisi ve kayıt defteri

**Manifest (`Cantle.toml`):**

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

- **Tek kilit dosyası (`Cantle.lock`):** Tüm paketlerin (Cantle ve yabancı) tam sürümleri, kaynak URL'leri, sha256 özetleri, köprü türü ve platform bilgisi burada. `cantle build --locked` ve `--frozen` tekrarlanabilirlik için.
- **Kayıt defteri (`pkg.cantle.dev`):** Seyrek dizin (sparse index) + CDN; değişmez tarball'lar; yayınlama API token veya CI'da OIDC "trusted publishing" ile; sürüm geri çekme (yank); isim sahipliği doğrulaması; kapsamlı adlar (`@kullanici/paket`) doğrulanmamış yayıncılar için.
- **Özel kayıt defterleri:** Şirket içi aynalar (`[registries]`), çevrimdışı satıcı (`cantle vendor`).
- **Derleme betikleri (`build.cnt`):** Varsayılan olarak **ağ erişimi yok**; gereken yetenekler manifestte bildirilir (`[build.capabilities] network = ["..."], env = [...]`), betik kum havuzunda çalışır. Bu, tedarik zinciri saldırılarına karşı en önemli savunmadır.
- **Güvenlik:** Yayıncı imzası (sigstore/cosign keyless), köken kanıtı (SLSA), kötü amaçlı yazılım taraması, `cantle audit` (OSV veritabanı), yazım hatası benzeri isim (typosquatting) uyarısı, 2FA zorunluluğu.
- **Dokümantasyon:** Yayınlanan her sürümün dokümanı otomatik `docs.cantle.dev`'te derlenir; doc testleri çalıştırılmadan yayın kabul edilmez.

### 14.2 Biçimlendirici (`cantle fmt`)

Wadler-Lindig/Prettier tarzı güzel yazdırıcı: deterministik, idempotent, yorumları korur. Yapılandırma yoktur (tek doğru biçim; satır genişliği 100); `@fmt(ignore)` ile istisna. `cantle fmt --check` CI'da zorunludur; editörlerde kaydetmede biçimlendirme.

### 14.3 Dil sunucusu (`cantle lsp`)

- **Özellikler:** artımlı tanılar, tanıma git, referanslar, hover (tür, doküman, efekt, bellek sınıfı, `@noalloc` işareti), tamamlama, inlay ipuçları (çıkarılan türler, parametre adları), yeniden adlandırma, hızlı düzeltmeler (tanıdan üretilen kod eylemleri), anlamsal renklendirme, çağrı hiyerarşisi, belge sembolleri, biçimlendirme, test/benchmark çalıştırma (code lens), imza yardımı.
- **Mimari:** `cantle-lsp` Rust ikilisi; `salsa` üzerinden artımlı; arka planda indeksleme; bellek bütçesi.
- **Editörler:** VS Code (resmi uzantı; 0.1), Neovim (yerleşik LSP), Helix, Zed, Emacs (eglot); JetBrains eklentisi 0.4.
- **Ayrıca:** Tree-sitter grameri (`tree-sitter-cantle`) GitHub Linguist, vurgulama ve kod arama için.

### 14.4 Hata ayıklayıcı (`cantle dbg`)

- **DAP sunucusu** (Debug Adapter Protocol); arka uç: LLDB (varsayılan), Linux'ta GDB/MI; Cantle türleri için güzel yazdırıcılar (pretty printers): `String`, `List`, `Map`, `Tensor`, `Id<T>`, `Shared<T>`.
- **Özellikler:** kesme noktaları, izleme, adım adım, koşullu kesme noktası, `dbg(x)` yardımcısı (değeri ve konumu yazdırır), async görev görünümü (0.3), arena/bellek görüntüleyici, geri izleme (backtrace) Cantle sembolleriyle.
- **Çökme raporları:** `CANTLE_BACKTRACE=1`; sembollü, okunabilir geri izleme; `--release`'te bile satır bilgisi isteğe bağlı (`debug = 1`).
- **Sanitizer entegrasyonu:** `cantle test --sanitizer=address|thread|undefined` (0.2) — `unsafe` kod ve FFI sınırları için.
- **Cantle Miri** (0.3): `unsafe` kodun UB'sini yakalayan yorumlayıcı; `cantle miri test`.

### 14.5 Playground ve dokümantasyon

- **Playground (`play.cantle.dev`):** Derleyicinin `wasm32-wasi` sürümü tarayıcıda çalışır (WASI shim); sunucu gerekmez, paylaşılabilir bağlantılar, örnekler, benchmark'lar, hata mesajı denemeleri.
- **Dokümantasyon:** `docs.cantle.dev` (statik site, arama), "Cantle Kitabı" (Türkçe ve İngilizce), dil referansı, hata indeksi, sürüm notları, RFC arşivi. `cantle doc` API dokümanı üretir; örnekler doc testi olarak çalışır.
- **Örnek galerisi:** `cantle-lang/examples` deposu: CLI, web sunucusu, web sayfası, oyun, ML, UI uygulaması, FFI köprüsü örnekleri.

### 14.6 `cantleup` ve sürüm kanalları

`rustup` benzeri araç zinciri yöneticisi: `stable`, `beta`, `nightly` kanalları; `cantleup default stable`; `cantleup target add`; bileşenler (LSP, Miri, profiler); kendini güncelleme; imzalı ikili doğrulaması. Proje bazlı sabitleme: `cantle-toolchain.toml` (`channel = "0.3"`). Kurulum: Windows MSI/winget/Scoop, macOS Homebrew/pkg, Linux deb/rpm/statik tarball, `curl … | sh` betiği (imza doğrulamalı).

---

## 15. Standart kütüphane

### 15.1 Katmanlar

| Katman | İçerik | Tahsis | Platform |
|---|---|---|---|
| `core` | İlkeller, `Option`, `Result`, iteratörler, dilimler (slices), `StringView`, aritmetik, SIMD tipleri, `Format`/`Show`, `Drop`, `Clone`, `Eq`, `Ord`, `Hash` | Yok | Yok (gömülü/çekirdek için) |
| `alloc` | `Box`, `Shared`, `Weak`, `List`, `String`, `Map`, `Set`, `Arena`, `Id` | Var | Yok |
| `std` | `io`, `fs`, `net`, `thread`, `sync`, `time`, `env`, `process`, `path`, `collections`, `json`, `regex`, `rand`, `hash`, `unicode`, `fmt`, `num`, `iter` | Var | Var (Windows/macOS/Linux) |
| `test` | `test`, `bench`, `expect`, `assert`, özellik testi (0.4), fuzz hedefi | Var | Var |
| `cantle-ml` | Tensörler, `grad`, nn, optim, veri, ONNX/safetensors/GGUF, DLPack | Var | CPU/GPU |
| `cantle-ui` | Bölüm 12 | Var | Masaüstü/web |
| `cantle-game` | ECS, render, ses, giriş, varlık | Var (`@noalloc` yollar) | Masaüstü |
| `cantle-web` | DOM, fetch, yönlendirme, SSR, sunucu | Var | wasm/native |
| `cantle-tui` | Terminal arayüzü (widget'lar, olaylar, çizim) | Var | Terminal |
| `cantle-bridge` | C/C++/Python/JS/Rust/JVM/.NET köprü yardımcıları | Değişir | Değişir |

### 15.2 İlkeler

- **Küçük çekirdek, güçlü temel:** `core` + `alloc` her şeyin üzerine kurulduğu temeldir; `no_std` benzeri mod (0.5) ile gömülü ve çekirdek kod yazılabilir.
- **Sürpriz yok:** `std` içinde gizli global durum, gizli tahsis, gizli iş parçacığı yoktur; her maliyet belgelenir.
- **Güvenli API, içeride `unsafe`:** `unsafe` kullanan modüller (allocator, string, io) Miri'den geçer.
- **"Piller dahil" ama kontrollü:** JSON, regex, HTTP istemcisi, zaman/tarih `std`'de; TLS ve kriptografi **kendi elimizle yazılmaz** — doğrulanmış C kütüphaneleri (mbedTLS/OpenSSL/libsodium) köprüyle gelir; `std.crypto` yalnızca hash (SHA-2, BLAKE3) ve güvenli rastgelelik içerir.
- **Koleksiyonlar:** `List` (Vec), `Map` (hash), `Set`, `Deque`, `BinaryHeap`; 0.3'te `BTreeMap`. İteratörler sıfır maliyetli adaptörler (`map`, `filter`, `fold`, `zip`, `enumerate`), `for` bunların üzerine kurulur.
- **Metin:** UTF-8; `String` (sahip) / `StringView` (ödünç); grapheme kümeleri Unicode verisiyle; biçimlendirme (`"{x:>8.2}"`), ayrıştırma.
- **Hata arayüzü:** `Error` arayüzü + `?` dönüşümleri (`From`), bağlam ekleme (`.context("dosya okunamadı")`).
- **Eşzamanlılık (0.3):** `thread`, `sync` (`Mutex`, `RwLock`, `Condvar`, `Atomic`, kanallar), `Task`, `Channel`.
- **Sürümleme:** `std` dile edition ile bağlıdır; 1.0'dan sonra kırıcı değişiklik yalnızca yeni edition'da; kullanımdan kaldırma en az bir sürüm önceden duyurulur.

### 15.3 Kapsam dışı (bilinçli)

Standart kütüphaneye **girmez:** web çerçevesi (ayrı `cantle-web`), ORM/veritabanı sürücüleri (ayrı paketler + köprüler), görüntü/ses kodekleri (köprü), kriptografi (köprü), GUI (ayrı `cantle-ui`), paket yöneticisi mantığı dışındaki araçlar. "Resmi" paketler (`cantle-ml`, `cantle-ui`, `cantle-game`, `cantle-web`) ayrı sürümlenir, ayrı depolarda yaşar, kayıt defterinde "resmi" rozetiyle yayınlanır.

---

## 16. Yabancı kütüphaneler: tek ekosistem, çok kaynak (Cantle Bridge)

### 16.1 Amaç ve ilke

Hedef: **"Cantle, neredeyse bütün dillerin kütüphanelerini ortak bir kütüphane gibi kullanabilir."** Bunun anlamı şudur: geliştirici tek bir paket yöneticisi (`cantle add`), tek bir manifest (`Cantle.toml`), tek bir kilit dosyası (`Cantle.lock`) ve tek bir dokümantasyon görünümü kullanır; paketin altında C, C++, Python, JavaScript/TypeScript, Rust, JVM, .NET veya WASM kodu olabilir. Her yabancı paket, **Cantle Bridge** adı verilen köprü katmanıyla tipli, güvenli bir Cantle API'sine dönüşür.

İlkeler:

1. **Tek kapı, çok kaynak.** `cantle add numpy --from pypi`, `cantle add sqlite --from c`, `cantle add lodash --from npm` hepsi aynı komuttur; farkı `--from` ve köprü türüdür.
2. **Köprü = sarmalayıcı + sözleşme.** Yabancı kod "sihirle" Cantle olmaz; etrafına tipli, güvenli, test edilmiş bir sarmalayıcı yazılır (elle ya da üretici ile).
3. **Sınır görünür ve `unsafe`'tir.** Her yabancı çağrı altta `unsafe`'tir; köprü, doğrulamayı (null denetimi, uzunluk, hata kodu, sahiplik) yapıp güvenli API sunar. Güven sınırı (trust boundary) her köprü için belgelenir.
4. **Maliyet gizlenmez.** Kopya, GIL, ABI dönüşümü, çalışma zamanı başlatma: hepsi belgelenir ve mümkün olduğunca türde/araçta görünür.
5. **Kum havuzu (sandbox) tercih edilir.** WASM bileşenleri (Component Model) mümkün olan her yerde en güvenli köprüdür; yerel köprüler (C, Python) daha hızlıdır ama daha az güvenlidir.

### 16.2 Birleşik paket modeli

Kayıt defterindeki her paket bir `kind` taşır: `cantle`, `c`, `cpp`, `py`, `js`, `rust`, `jvm`, `dotnet`, `wasm`. `cantle add` bu türe göre doğru köprüyü ve derleme adımlarını seçer; sonuç `Cantle.lock`'a yazılır.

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

| Kaynak | Mekanizma | Otomasyon | Zorluk | Sürüm |
|---|---|---|---|---|
| **C** | C ABI; `cantle bind c --header x.h` → `extern "c"` bildirimleri + güvenli sarmalayıcı iskeleti | Yüksek (başlık → imza) | Düşük | **0.1** |
| **C++** | C ABI + ince `extern "C"` shim (elle veya yarı otomatik); sistem C++ derleyicisiyle derleme | Orta (şablonlar/ABI yok) | Orta | 0.2 |
| **JS (tarayıcı)** | `extern "js"` + wasm-bindgen tarzı yapıştırıcı; `web.dom` önceden üretilmiş köprü | Yüksek | Düşük–Orta | 0.2 |
| **WASM** | WASI + Component Model (WIT) — herhangi bir dilin wasm bileşeni; wasmtime C API ile gömme | Yüksek (WIT tipli) | Orta | 0.4 |
| **Python** | Gömülü CPython (`libpython`) + PyO3 tarzı API; buffer protocol / DLPack ile sıfır kopya; GIL yönetimi; ters yönde Python eklentisi üretme | Orta | Orta | 0.4 |
| **Rust** | Kararlı ABI yok → `extern "C"` + `cbindgen`; `cargo build --release` ile `staticlib` | Orta | Orta | 0.5 |
| **JS (Node.js)** | N-API (kararlı ABI) ile `.node` eklentisi | Orta | Orta | 0.5 |
| **JVM** | JNI Invocation API ile JVM gömme veya GraalVM native-image paylaşımlı kütüphane; yansıma ile sarmalayıcı üretimi | Düşük–Orta | Yüksek | 0.6 |
| **.NET** | NativeAOT ile `UnmanagedCallersOnly` dışa aktarımlar veya `hostfxr` ile CoreCLR barındırma | Düşük–Orta | Yüksek | 0.6 |
| **Diğer** (Lua, Ruby, PHP...) | Lua: gömülü (küçük); Ruby: C API; PHP: C ABI | Değişir | Değişir | 0.6+ (topluluk) |

### 16.3 C köprüsü (0.1) — ekosistemin temeli

C ABI, dünyanın tek evrensel kararlı ikili arayüzüdür; neredeyse her dil C ABI'ye çıkabilir. Cantle'nin ilk köprüsü budur.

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
        var ham: *mut sqlite3 = unsafe { null }
        let kod = unsafe { sqlite3_open(yol.to_cstr(), &mut ham) }
        if kod != 0 { return Err(SqliteHata(kod)) }
        Ok(Veritabani { ham })
    }
}

impl Drop for Veritabani {
    fn drop(inout self) { unsafe { sqlite3_close(self.ham) } }
}
```

- **Üretilen:** `extern "c"` imzaları, `@repr(c)` struct'lar, sabitler, enum değerleri; **elle yazılan:** sahiplik kararları, hata eşlemesi, `Drop`.
- **Sınırlar:** C makroları çağrılamaz (sabitler ayrıştırılır); değişken argümanlı (`printf` tarzı) fonksiyonlar sınırlı; `setjmp/longjmp` Cantle yığın çerçeveleri üzerinden yasaktır; bit alanları (bitfields) sarmalayıcı gerektirir.
- **Derleme:** Sistem C derleyicisi (MSVC, clang, gcc) veya satıcılı kaynaklar (`cc` benzeri sürücü) kullanılır; Windows'ta MSVC Build Tools gerekir (kurulum sihirbazı denetler).
- **Sahiplik:** C işaretçileri `unsafe`; sarmalayıcı kimin serbest bırakacağını (`Drop`, `close()`) belirler ve belgeler.

### 16.4 C++ köprüsü (0.2)

C++'ın kararlı bir ABI'si yoktur (isim düzenleme, şablonlar, istisnalar, stdlib ABI'si). Yaklaşım:

- **İnce `extern "C"` shim:** Her C++ kütüphanesi için küçük bir C sarmalayıcı yazılır (`extern "C"` fonksiyonlar + opak tutamaçlar), sistem C++ derleyicisiyle derlenir, Cantle C ABI üzerinden çağırır. Şablonlar shim içinde somutlaştırılır.
- **Yarı otomatik (0.4):** `libclang` tabanlı `cantle bind cpp`, basit sınıflar için shim iskeleti üretir; şablon metaprogramlama ve istisnalar elle ele alınır.
- **Dürüst:** "C++ kütüphanelerinin çoğu C ABI'si sunmaz; sarmalayıcı yazmak gerekir." Bu, Carbon'ın on yıllık hedefinin küçük bir kısmıdır; Cantle C++'ı **çağırır**, C++'ın yerine geçmez. `Drop` ↔ RAII, `Result` ↔ C++ istisnaları (shim'de `try/catch` ile yakalanır).

### 16.5 Python köprüsü (0.4) — AI için kritik halka

İki yön vardır:

**A) Cantle'dan Python çağırma (gömülü CPython):**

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

- **GIL (Global Interpreter Lock):** Python çağrıları GIL'i alır; `cantle-py` GIL'i güvenli bir tutamaçla yönetir (`with gil { ... }`), uzun süren yerel hesaplamalarda GIL serbest bırakılır. Python 3.13+ serbest iş parçacıklı (free-threaded) yapılar da desteklenir (0.5).
- **Sıfır kopya:** NumPy dizileri **buffer protocol**, PyTorch/JAX tensörleri **DLPack** ile kopyasız paylaşılır; `TensorView` ve `DLPack` türleri `cantle-ml` içinde birinci sınıftır.
- **Hata eşlemesi:** Python istisnaları `PyError`'a (tür, mesaj, geri izleme) çevrilir; `?` ile yayılır.
- **Referans sayımı:** `Py<T>` sarmalayıcısı CPython referans sayımını RAII ile yönetir; sızıntılar testlerde denetlenir.

**B) Python'dan Cantle çağırma (Python eklentisi üretme):**

```cnt
@export(py)
fn hizli_toplam(x: TensorView<Float32, [N]>) -> Float32 {
    var s = 0.0
    for i in 0..<N { s += x[i] }
    s
}
```

`cantle build --python` bir Python eklentisi (`.so`/`.pyd`) ve `pyproject.toml` üretir; `pip install` edilebilir tekerlek (wheel) `cantle py build` ile oluşturulur (maturin benzeri). Böylece Cantle ile yazılmış hızlı bir çekirdek, Python ekosisteminin içine doğrudan girer.

**Dürüst bedeller:** GIL (serbest iş parçacıklı Python yaygınlaşana kadar) iş parçacığı ölçeklenmesini sınırlar; çağrı başına ~0.1–1 µs ek yük; dönüşüm maliyeti (buffer/DLPack kullanılmazsa); CPython çalışma zamanının kurulu olması veya gömülmesi (10–30 MB) dağıtımı zorlaştırır; iki çalışma zamanının hata ayıklaması; Python paketlerinin kendi çözümleyicisi (`pip`) devreye girer — Cantle iki paket yöneticisini birleştirmez, Python paketlerini olduğu gibi kullanır ve sürümü kilitler.

### 16.6 JavaScript/TypeScript köprüsü (tarayıcı 0.2, Node 0.5)

- **Tarayıcı:** `extern "js"` bildirimleri; `cantle bind js` wasm-bindgen tarzı yapıştırıcı üretir: dizeler ve diziler doğrusal bellekte (linear memory) geçer, `Promise` ↔ Cantle `async`, `JsValue` opak tutamaçtır. `web.dom`, `web.fetch`, `web.canvas` köprüleri WebIDL'den üretilmiştir.
- **Node.js:** N-API (kararlı ABI) ile `.node` eklentisi; `cantle build --node`; async işler `napi_async_work` ve threadsafe function ile.
- **Dürüst bedeller:** JavaScript'in GC'si vardır; JS nesneleri bizim bellek modelimizde değildir → `JsValue` tutamaçları elle/sonlandırıcı ile bırakılır. Çağrı başına ~50–200 ns; olay döngüsü tek iş parçacıklıdır (engelleyen çağrı yasak). TypeScript tipleri çalışma zamanında yoktur; `cantle bind js` `.d.ts` dosyasından Cantle imzaları üretir, ama tipler "en iyi çaba"dır. Tarayıcıda DOM'a her erişim sınır geçişidir; sıcak döngüde DOM'a tek tek yazmak yerine toplu güncelleme gerekir.
- **Alternatif:** QuickJS gömme (0.5) — Node gerektirmeyen küçük betik eklentileri için.

### 16.7 WASM Component Model: "her dil için tek köprü" (0.4)

Herhangi bir dil WASM bileşenine derlenebiliyorsa (Rust, C/C++, Go/TinyGo, Python `componentize-py`, JS `jco`, C#, Kotlin...), dışa aktardığı **WIT** arayüzleri tiplidir ve Cantle bunları `cantle add wasm:...` ile içe aktarır. Bileşen, wasmtime C API'si ile süreç içinde (veya tarayıcıda) **kum havuzunda** çalışır.

- **Avantajlar:** Yetenek tabanlı kum havuzu (dosya/ağ erişimi açıkça verilir), tipli arayüz, ABI kayması yok, dil bağımsız, tek köprüyle onlarca dil.
- **Bedeller:** Sınırda kopyalama; çalışma zamanı ek yükü; her kütüphane WASM'a derlenemez (iş parçacıkları, GIL, sistem çağrıları, GPU); WASI preview 2 olgunlaşıyor.
- **Stratejik değer:** "Bütün dillerin kütüphaneleri tek kütüphane gibi" hedefine en yakın yol budur; ama yalnızca WASM'a derlenen alt kümeyi kapsar. Yerel köprüler (C, Python) hız ve kapsam için gerekli olmaya devam eder.

### 16.8 Rust, JVM, .NET

- **Rust (0.5):** Kararlı ABI yoktur; `#[no_mangle] pub extern "C"` + `cbindgen` başlıkları; `cantle bind rust --crate yol` `cargo build --release` ile `staticlib` üretir ve bağları yazar. Generikler, trait'ler, `Result`/`Option` sınırı geçmez (C'ye indirgenir); panikler sınırda `catch_unwind` ile yakalanır. Rust'ın kendi tür sistemi Cantle'ye taşınmaz.
- **JVM (0.6):** JNI Invocation API ile `libjvm` yüklenir, JVM oluşturulur, sınıflar yüklenir, metotlar çağrılır; ya da GraalVM `native-image` ile paylaşımlı kütüphane üretilip C giriş noktaları çağrılır (daha iyi başlangıç). Sarmalayıcı üretimi sınıf taraması/yansıma ile yarı otomatik. **Dürüst:** JVM kütüphanesi kullanmak, JVM'i içine gömmek demektir: ~100 ms+ başlangıç, onlarca MB bellek, çöp toplayıcı (JVM'in kendi GC'si) geri gelir. Bu yüzden JVM köprüsü "son çare" olarak konumlanır.
- **.NET (0.6):** Tercih: C# kütüphanesini **NativeAOT** ile derleyip `UnmanagedCallersOnly` giriş noktalarıyla yerel paylaşımlı kütüphane üretmek (GC yok, hızlı başlangıç). Alternatif: `hostfxr`/`nethost` ile CoreCLR barındırma (ağır; GC ve çalışma zamanı gelir). Sarmalayıcı üretimi derleme meta verisinden (0.6).

### 16.9 Ortak sorunlar ve dürüst sınırlar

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

**Bir örnek — tek projede üç dil:** `cantle new analiz` → `sqlite` (C köprüsü) ile veri okunur, `cantle-ml` ile küçük bir model eğitilir, `numpy` (Python köprüsü) ile istatistik alınır, sonuç `cantle-web` ile tek sayfa olarak sunulur. Kullanıcı tek dil yazar; altında C, Python ve Cantle çalışır; `cantle build --release` tek ikili üretir (gömülü Python ile ~25 MB, gömülmeden ~2 MB + sistem Python'u).

### 16.10 Köprü yol haritası

| Sürüm | Köprü | Neden o sırada |
|---|---|---|
| 0.1 | **C** | Ekosistemin temeli; `cantle bind c`; 0.1'in "mevcut kütüphaneleri kullanabilme" iddiasını kanıtlar |
| 0.2 | C++ shim, tarayıcı JS (`extern "js"` + `web.dom`) | Web hedefi ve C++ kütüphaneleri |
| 0.3 | WASI, `cbindgen` altyapısı | Sunucu/edge; Rust köprüsünün (0.5) temeli |
| 0.4 | **Python** (gömme + DLPack) ve **WASM Component Model** | AI fazı; "her dil için tek köprü" |
| 0.5 | Node N-API, QuickJS | JS ekosistemi |
| 0.6 | JVM, .NET | Kurumsal ekosistem (son çare, ağır) |

---

## 17. Güvenlik

### 17.1 Dil düzeyinde

- **Bellek güvenliği:** Güvenli alt küme UB içermez; sınır denetimi, taşma denetimi (debug), ömür denetimi, çift serbest bırakma yok.
- **Veri yarışı yok:** `Send`/`Sync` kısıtları, aktör izolasyonu, `inout` dışlayıcılığı.
- **`unsafe` denetimi:** Gerekçe zorunlu; `cantle miri test`; ASan/TSan/UBSan entegrasyonu; `unsafe` kullanan paket oranı hedefi <%5.
- **Kesinlik (determinizm):** `@noalloc`, taşma/sınır denetimleri, `Result` zorunluluğu; `panic` yalnızca bug.
- **Kum havuzu:** WASM bileşenleri yetenek tabanlı kum havuzunda; `@noalloc` çekirdekler.

### 17.2 Araç zinciri ve tedarik zinciri

- **Tekrarlanabilir derleme:** `--remap-path-prefix`, zaman damgası yok, sıralı çıktı; her sürüm ikilisi aynı girdilerle aynı özeti verir.
- **İmzalı sürümler:** cosign/sigstore imzası, sha256 özetleri, `cantleup` doğrulaması; GitHub Releases'da SLSA köken kanıtı.
- **SBOM:** `cantle sbom --format cyclonedx`; her ikili için yazılım malzeme listesi.
- **Bağımlılık denetimi:** `cantle audit` (OSV veritabanı), `Cantle.lock` bütünlüğü, yank uyarıları, lisans uyumluluğu.
- **Kayıt defteri savunması:** Yayıncı 2FA, OIDC trusted publishing (token sızıntısı yok), isim sahipliği doğrulaması, typosquatting sezgileri, kötü amaçlı yazılım taraması, isim kullanma politikası.
- **Derleme betikleri:** Varsayılan ağ yok; yetenekler bildirimli; kum havuzu (seccomp/AppContainer benzeri); `cantle build --sandbox`.
- **Açıklama süreci:** `SECURITY.md`, 90 gün koordineli açıklama, CVE, `CantleSec` danışma veritabanı, ödül programı (1.0 sonrası).

### 17.3 Yapay zeka ve veri güvenliği

- **Model dosyaları güvenilmez girdidir:** ONNX/GGUF/safetensors ayrıştırıcıları güvenli Cantle kodunda yazılır, sınır denetimleri ve kaynak limitleriyle; fuzz testleri zorunlu.
- **`pickle` yasak:** Python köprüsü `pickle` ile model yüklemeyi önermez; `safetensors` tercih edilir.
- **Model imzalama ve köken:** `cantle ml sign` / `verify` (0.5); model kartı (model card) meta verisi.
- **Veri kaçışı:** `io` efekti (0.5) ile ağ/dosya erişimi imzada görünür; kum havuzlu çıkarım (WASM) mümkün.

### 17.4 Tehdit modeli (özet)

| Tehdit | Azaltma |
|---|---|
| Bellek bozulması (C/C++ kütüphaneleri) | Köprü sarmalayıcıları, `unsafe` sınırı, Miri/sanitizer, WASM tercihi |
| Kötü amaçlı paket | İmza, köken kanıtı, tarama, `cantle audit`, isim politikası, gözden geçirilmiş "resmi" paketler |
| Tedarik zinciri derleme betiği | Ağsız varsayılan, yetenek bildirimi, kum havuzu |
| Veri yarışı | `Send`/`Sync`, aktörler, `inout` dışlayıcılığı |
| Kaynak tükenmesi (DoS) | `@noalloc`, bellek limitleri, WASM kum havuzu kaynak sınırları |
| Yabancı çalışma zamanı açığı (Python/JVM/.NET) | Güncel sürüm zorunluluğu, `cantle audit`, kum havuzu |
| Model/veri zehirlenmesi | Model imzalama, köken, `pickle` yasağı |

---

## 18. Test ve ölçüm

### 18.1 Test piramidi

| Katman | Ne test eder | Nerede | Sürüm |
|---|---|---|---|
| **Tanı testleri (golden)** | Her hata/uyarı kodu, mesaj biçimi, öneri | `tests/ui/` | 0.1 |
| **Uyumluluk (conformance)** | Her dil özelliği, uç durumlar; beklenen çıktı | `tests/conformance/*.cnt` | 0.1 (150+) |
| **Referans yorumlayıcı** | Dilin anlamının yürütülebilir tanımı (spec oracle); derleyici çıktısıyla karşılaştırma | `compiler/crates/cantle-interp/` | 0.2 |
| **Diferansiyel test** | O0 vs O3, JIT vs AOT, CPU vs GPU çekirdeği aynı sonucu vermeli | `tests/diff/` | 0.2 |
| **Birim testleri** | Derleyici crate'leri (Rust), stdlib (Cantle `test` blokları) | her crate / `stdlib/` | 0.1 |
| **Özellik testleri** | Koleksiyonlar, ayrıştırıcılar, biçimlendirme, sayısal işlemler | `tests/property/` | 0.3 |
| **Fuzz** | Parser, tip denetleyici, JSON/ONNX/GGUF ayrıştırıcıları, `unsafe` | `tests/fuzz/`, `cantle test --fuzz` | 0.1 (smoke), 0.3 (tam) |
| **Miri** | `unsafe` kodun tanımsız davranışı | `cantle miri test` | 0.3 |
| **Sanitizer** | ASan/TSan/UBSan, FFI sınırları | CI | 0.2 |
| **Entegrasyon** | Örnek projeler (CLI, web, oyun, UI) derlenir ve çalışır | `tests/integration/`, `examples/` | 0.1 |
| **Köprü uyum testleri** | Her köprü (C, Python, JS...) için sözleşme testleri | `bridges/*/tests/` | köprü sürümüyle |
| **UI testleri** | Altın görüntü, düzen birim testleri, erişilebilirlik ağacı | `cantle-ui` | 0.5 |
| **Benchmark regresyonu** | %3'ten fazla yavaşlama PR'ı bloklar (gürültü payıyla) | nightly CI | 0.1 |

**Kurallar:** (1) Her hata için önce test yazılır ("test olmadan düzeltme yok"). (2) Derleyici paniği (ICE) bir hatadır; her ICE için issue açılır. (3) Conformance testleri dil referansındaki her maddeye bağlanır. (4) CI matrisi: Ubuntu, macOS (arm64), Windows × stable/beta/nightly; `sccache` ile önbellek; nightly'de fuzz smoke ve benchmark.

### 18.2 Benchmark metodolojisi

**Programlar (`benchmarks/`):** n-body, spectral-norm, mandelbrot, fannkuch-redux, binary-trees (`Shared`/`Weak` ağırlıklı), regex-redux, JSON ayrıştırma, HTTP istek/yanıt (wrk), matris çarpımı (CPU ve GPU), MLP eğitim adımı, transformer çıkarımı, 10 bin varlıklı oyun döngüsü, 10 bin düğümlü UI kare süresi.

**Adil ölçüm kuralları:** Aynı algoritma, aynı optimizasyon seviyesi (`-O3`/`--release`), aynı LLVM sürümü, kaynak kodu açık, donanım ve işletim sistemi belirtilmiş, en az 5 tekrar, medyan + p95 + güven aralığı, ısınma turu, CPU governor notu, diğer dillerde "iyi niyetli ayar" (o dilin topluluğunun önerdiği bayraklar). Sonuçlar `benchmarks/RESULTS.md`'de yayınlanır — **kaybedilenler dahil.**

**Karşılaştırma kümesi:** Rust, C++ (clang -O3), C, Go, Java, CPython, Node.js, Julia, Zig; Mojo (kurulabilirse).

**Araçlar:** `cantle bench` (istatistik: medyan, p95, güven aralığı, ısınma), `hyperfine`, `perf`, alev grafiği (`cantle profile`).

**"Yalan söylememe" politikası:** Kötü sonuç da yayınlanır; `benchmarks/RESULTS.md`'de "Cantle nerede yavaş" bölümü vardır. Hedef tablosu (Bölüm 2.4) her sürümde ölçümle güncellenir; tutmayan hedef ya düzeltilir ya da gerekçesiyle açıklanır.

### 18.3 Ergonomi ve güvenilirlik ölçümleri

- **Ergonomi çalışması (0.2):** 10 küçük program (JSON ayrıştırıcı, HTTP istemcisi, matris, bağlı liste, ağaç, sunucu, CLI...) hem Rust hem Cantle ile yazılır; satır sayısı, ödünç/ömür anotasyonu sayısı, ilk derlemede hata sayısı, hatadan çalışan koda kadar geçen süre ölçülür. Bu, "Rust'ın yazım yükünü azaltma" iddiasının kanıtıdır (veya çürütülmesidir).
- **Hata mesajı anketi:** Dış kullanıcılara ilk 20 tanı gösterilir; anlaşılırlık 1–5 puanlanır; hedef ortalama ≥ 4.
- **Derleyici güvenilirliği:** 24 saatlik fuzz'ta sıfır panik; `cantle` ikilisinin kendisi sanitizer altında test edilir.

---

## 19. Yol haritası, gerçekçi MVP, efor ve ekip

### 19.1 Fazlar

Süreler iki senaryo içindir: **Ekip** = 3–5 tam zamanlı deneyimli mühendis (1 dil/derleyici, 1 runtime/arka uç/araç, 1 stdlib/kütüphane + topluluk; UI ve ML fazlarında geçici uzmanlar). **Solo** = tek kişi tam zamanlı (yarı zamanlıysa süreleri 2–2,5 ile çarp).

| Faz | Sürüm | Ekip | Solo | Ana çıktı | Çıkış kriteri |
|---|---|---|---|---|---|
| 0. Temel | — | 2 ay | 3 ay | Dil referansı taslağı, gramer, RFC-0001…0010, karar günlüğü, isim/lisans kararı, repo iskeleti (özel) | Gramer + tip/ödünç kuralları yazılı; 5 dış inceleme; 10 RFC karara bağlı |
| 1. **Kıvılcım** | **0.1** | 5–6 ay | 8–11 ay | Dil çekirdeği, GC'siz bellek modeli, LLVM, C FFI, CLI, LSP-min, std-core, 3 OS | 150+ conformance; 6 benchmark; n-body Rust'ın %20'si içinde; 0.1.0 sürümü; 24s fuzz'ta 0 panik |
| 2. Araçlar | 0.2–0.3 | 7–9 ay | 12–18 ay | `region`, `any` (dinamik arayüz), wasm (WASI+web), paket yöneticisi + kayıt defteri alfa, tam LSP, hata ayıklayıcı, REPL, C++ shim, async/aktörler (0.3), playground | 0.3.0; 20 dış paket; 0.3'te `region` ergonomi çalışması; 10k LOC artımlı derleme < 1 s |
| 3. AI | 0.4 | 9–12 ay | 2–3 yıl | Tensörler, `grad`, `cantle-ml`, GPU (SPIR-V), Python köprüsü, ONNX/DLPack, WASM Component | MNIST MLP eğitimi; küçük transformer çıkarımı; PyTorch köprüsü çalışır; biçim hatası derlemede yakalanır |
| 4. **Cantle UI** | 0.5 | 9–12 ay (paralel) | 2–3 yıl | UI 0.1: 3 OS masaüstü, 25 widget, sıcak yeniden yükleme, denetçi, erişilebilirlik temeli | 2 demo uygulama; 10k düğüm 60 fps; kare başına 0 tahsis (kararlı durum) |
| 5. Oyun | 0.6 | 6–9 ay | 1–1,5 yıl | ECS, 2D render, ses, varlık boru hattı, sıcak yeniden yükleme, örnek oyun; UI 0.2 web | 2D oyun demosu 60 fps; `@noalloc` kare döngüsü doğrulaması |
| 6. Olgunluk | 0.7–1.0 | 12–18 ay | 2–3 yıl | Mobil (0.7), JVM/.NET köprüleri, dil referansı 1.0, edition, kararlılık, güvenlik denetimi, vakıf/yönetişim | 1.0.0; 1.0 sonrası kırıcı değişiklik yok; dış denetim raporu |

**Toplam:** Ekip senaryosu ~4,5–5 yıl (2027 başında 3–4 FTE ile 1.0 → 2031); solo tam zamanlı ~9–12 yıl. Bu tablo, "milyonlara açılacak" bir dilin gerçekçi takvimidir; daha hızlısı için daha fazla insan gerekir, daha azı için kapsam küçültülür.

### 19.2 Efor (kişi-ay)

| Faz | Kişi-ay (düşük–yüksek) |
|---|---|
| 0. Temel | 4–6 |
| 1. Kıvılcım (0.1) | 14–18 |
| 2. Araçlar (0.2–0.3) | 24–32 |
| 3. AI (0.4) | 24–32 |
| 4. Cantle UI (0.5) | 30–42 |
| 5. Oyun (0.6) | 15–22 |
| 6. Olgunluk (1.0) | 30–45 |
| **Toplam** | **~141–197 kişi-ay (≈ 12–16 kişi-yıl)** |

Bu, **çekirdek ürün** içindir; topluluk katkıları, köprüler, dokümantasyon ve pazarlama hariçtir (onlar bu sayıyı aşağı çeker).

### 19.3 MVP: Cantle 0.1 "Kıvılcım" — kesin kapsam

**GİRER:**

- **Sözdizimi:** `fn`, `let`/`var`, `struct`, `enum`, `match` (kapsayıcı, guard'lı), `if`/`while`/`for`, aralıklar, kapanışlar, metin enterpolasyonu, modüller, `use`, `pub`, öznitelikler (`@derive`, `@noalloc`, `@deprecated`), `test`/`bench`/`expect`.
- **Tipler:** ilkeller, `String`, `List`, `Map`, `Set`, `Option`, `Result`, demetler, `Array<T, N>`, fonksiyon tipleri; generikler (monomorfize), arayüzler (statik dağıtım), temel const generics (`Array<T, N>`); `?`; `@must_use`.
- **Bellek:** değer semantiği + CoW; `let`/`inout`/`sink`; çıkarılan ömürler; `Box<T>`; `Shared<T>`/`Weak<T>`; `Drop`; `@noalloc` doğrulaması; `unsafe` blokları ve ham işaretçiler.
- **Arka uç:** LLVM; x86_64 Windows, x86_64/aarch64 macOS, x86_64 Linux (glibc + musl); debug bilgisi; `--release`.
- **Çalışma zamanı:** ayırıcı, panik + geri izleme, başlangıç; tek iş parçacıklı.
- **C FFI:** `extern "c"`, `cantle bind c --header`, sistem kütüphanesi bağlama, `Drop` sarmalayıcıları.
- **CLI:** `new`, `init`, `add` (yol/git bağımlılığı), `build`, `run`, `test`, `bench`, `fmt`, `lint`, `clean`, `--target`, `--json` tanılar, kabuk tamamlama; `cantleup`.
- **Standart kütüphane:** `core` + `alloc` + `std`-min: `io` (yazdır/oku), `fs` temelleri, `env`/`args`, `path`, `math`, `time`, `collections` (`List`, `Map`, `Set`), iteratörler, metin biçimlendirme/ayrıştırma, `rand` (PCG), `json` (0.1.x'te).
- **LSP:** tanılar, hover, tanıma git, tamamlama (temel), biçimlendirme.
- **Dokümantasyon:** "Cantle Kitabı" (EN + TR), dil referansı, 25 örnek, hata indeksi, sürüm notları.
- **Kalite:** 150+ conformance, 6 benchmark, 50+ tanı testi, 3 OS CI, parser fuzz smoke, 24 saatlik fuzz'ta 0 panik.

**GİRMEZ (bilinçli olarak):** async/aktörler/efektler, makrolar, `region` (0.2), `any` dinamik arayüzler (0.2), wasm (0.2), paket kayıt defteri (0.1'de yalnızca yol/git bağımlılığı), hata ayıklayıcı entegrasyonu, Python/JS köprüleri, GPU/AI, UI, oyun, self-hosting, kararlılık vaadi, `no_std`/gömülü.

**0.1 vitrin demoları:** (1) `cantle new merhaba && cantle run`. (2) `cantle new arac --template cli`: dosya okuyan, JSON ayrıştıran, tablo yazdıran CLI. (3) `cantle bind c --header sqlite3.h`: SQLite'ı Cantle'den kullanan küçük program (C köprüsünün kanıtı). (4) `benchmarks/`: n-body, spectral-norm, binary-trees (`Shared`/`Weak`), JSON. (5) "Aynı iş, üç bellek": aynı bağlı listeyi `Box`, `Shared`/`Weak` ve `region` (0.2) ile yazıp maliyetleri ölçmek. (6) `cantle run --stats`: sıfır GC, tahsis sayısı, süre.

### 19.4 Ekip, roller, fon

- **Çekirdek ekip (3–4 kişi):** (1) Dil/derleyici ön yüz (lexer, parser, tipler, ödünç/ömür), (2) Runtime/arka uç/kod üretimi + araçlar (LLVM, Cranelift, MIR, CLI), (3) Standart kütüphane + köprüler + topluluk/dokümantasyon. Faz 4'te grafik/UI mühendisi + tasarımcı; Faz 3'te ML mühendisi.
- **Solo senaryo:** Önce derleyici; UI ve ML için danışman/katkıcı; "good first issue" etiketiyle topluluk katkısı; her kritik alanda en az iki kişi yetkin olacak şekilde dokümantasyon (bus factor ≥ 2).
- **Fon:** GitHub Sponsors / Open Collective; araştırma hibeleri (NLnet, Sovereign Tech Fund gibi Avrupa programları; uygunluk araştırılmalı), kurumsal sponsorluk; 1.0 sonrası destek/training sözleşmeleri. Lisans gelir modeli yoktur (MIT/Apache).
- **Gerçekçi solo takvim:** tam zamanlı 0.1 ≈ 9–11 ay; yarı zamanlı 0.1 ≈ 2 yıl; solo 1.0 ≈ 9–12 yıl.

---

## 20. Depo yapısı

**Monorepo: `cantle-lang/cantle`** (derleyici, çalışma zamanı, standart kütüphane, araçlar, testler, dokümanlar tek yerde; atomik değişiklik ve tek sürüm).

```
cantle/
├─ compiler/                  # Rust workspace
│  ├─ Cargo.toml
│  └─ crates/
│     ├─ cantle-lexer/        cantle-parser/       cantle-syntax/
│     ├─ cantle-hir/          cantle-types/        cantle-borrow/
│     ├─ cantle-effects/      cantle-mir/          cantle-opt/
│     ├─ cantle-const-eval/   cantle-diagnostics/  cantle-db/
│     ├─ cantle-codegen-llvm/ cantle-codegen-cranelift/ cantle-codegen-gpu/
│     ├─ cantle-interp/       cantle-cli/          cantle-lsp/
│     ├─ cantle-fmt/          cantle-lint/         cantle-doc/
│     ├─ cantle-test/         cantle-bench/        cantle-bindgen/
│     └─ cantle-abi/
├─ runtime/                   # cantle-rt (Rust, C ABI): ayırıcı, panik, iş parçacığı
├─ stdlib/                    # Cantle kaynak kodu
│  ├─ core/  alloc/  std/  test/
├─ bridges/                   # köprü crates: c, cpp, py, js, rust, jvm, dotnet, wasm
├─ tools/
│  ├─ cantleup/               # araç zinciri yöneticisi
│  ├─ vscode-cantle/          # VS Code uzantısı
│  ├─ tree-sitter-cantle/     # gramer (vurgulama)
│  ├─ playground/             # play.cantle.dev (wasm)
│  └─ xtask/                  # derleme/sürüm otomasyonu
├─ tests/
│  ├─ conformance/            # .cnt uyumluluk testleri
│  ├─ ui/                     # tanı (golden) testleri
│  ├─ integration/            # örnek projeler
│  ├─ fuzz/                   # fuzz hedefleri
│  └─ diff/                   # diferansiyel testler
├─ benchmarks/                # programlar + harness + RESULTS.md
├─ examples/                  # merhaba, cli, json, sqlite-bridge, web, ...
├─ docs/
│  ├─ book/                   # Cantle Kitabı (en/, tr/)
│  ├─ reference/              # dil referansı
│  ├─ error-index/            # E0xxx açıklamaları
│  └─ internals/              # derleyici iç yapısı
├─ rfcs/                      # 0000-template.md, accepted/, rejected/
├─ decisions/                 # ADR (mimari karar kayıtları)
├─ .github/                   # workflows/, ISSUE_TEMPLATE/, CODEOWNERS, FUNDING.yml
├─ Cargo.toml  rust-toolchain.toml  rustfmt.toml  clippy.toml
├─ README.md  ROADMAP.md  CHANGELOG.md
├─ CONTRIBUTING.md  CODE_OF_CONDUCT.md  SECURITY.md  GOVERNANCE.md  SUPPORT.md
└─ LICENSE-MIT  LICENSE-APACHE  TRADEMARK.md
```

**Ayrı depolar (zamanı gelince, `cantle-lang` organizasyonu altında):** `cantle-ui`, `cantle-ml`, `cantle-game`, `cantle-web`, `cantle-tui`, `cantle-registry` (kayıt defteri sunucusu), `website` (cantle.dev), `awesome-cantle`, `examples` (büyük örnekler). Ayrı sürüm çizelgesi ve ayrı bakımcı ekibi gerektirdikleri için ayrılırlar; derleyiciye bağımlılıkları sürümlü paket olarak kayıt defterinden gelir.

**Dal ve etiket düzeni:** `main` korumalı; `release/0.1`, `release/0.2` dalları; etiketler `v0.1.0`; nightly `nightly` etiketi; sürüm notları `git-cliff` ile.

---

## 21. GitHub, lisans, yönetişim ve sürüm süreci

> Bu bölüm **ileride** yapılacakları planlar; bu turda hiçbir depo oluşturulmaz veya yayınlanmaz.

### 21.1 Depo kurulumu (0.1 öncesi, Phase 0 sonu)

- **Organizasyon:** `github.com/cantle-lang`; depo: `cantle` (herkese açık olmadan önce özel).
- **Zorunlu dosyalar:** `README.md` (vizyon, 60 saniyede örnek, kurulum, yol haritası bağlantısı, katkı daveti), `LICENSE-MIT`, `LICENSE-APACHE`, `CONTRIBUTING.md` (kaynaktan derleme, test, RFC süreci, commit biçimi: Conventional Commits + DCO sign-off), `CODE_OF_CONDUCT.md` (Contributor Covenant 2.1), `SECURITY.md` (özel bildirim, 90 gün), `GOVERNANCE.md`, `SUPPORT.md`, `ROADMAP.md`, `CHANGELOG.md`, `TRADEMARK.md`.
- **Issue/PR şablonları:** hata (sürüm, hedef, en küçük yeniden üretim), özellik (önce RFC), doküman; PR kontrol listesi (test, doküman, benchmark etkisi, `cantle fmt --check`, DCO).
- **Etiketler:** `A-compiler`, `A-types`, `A-borrow`, `A-std`, `A-docs`, `A-tooling`, `A-bridge`, `A-ui`, `A-ml`; `C-bug`, `C-enhancement`, `C-perf`, `C-security`; `E-easy`, `E-medium`, `E-hard`; `T-rfc`; `P-high`; `good first issue`.
- **Tartışmalar:** GitHub Discussions (Duyurular, Fikirler, Soru-Cevap, Gösterim); Discord/Matrix 0.2'de.
- **Kod sahipliği ve korumalar:** `CODEOWNERS`; `main`'de zorunlu inceleme, zorunlu CI, doğrusal geçmiş, merge queue; Dependabot; sürüm taslağı.
- **CI (GitHub Actions):** `fmt`, `clippy`, `test` (Linux/macOS/Windows), `ui` (tanı testleri), `conformance`, `docs`, nightly `fuzz` (kısa), nightly `bench` (sabit donanımlı runner), haftalık sanal makinede `cantleup` testi. Önbellek: `sccache` + Cargo cache.
- **Sürüm otomasyonu:** `cargo-dist` (veya `release-plz`) ile ikililer; imzalı (cosign), sha256, SLSA köken kanıtı; kurulum betiği; Homebrew tap, Scoop/winget, Docker imajı; VS Code Marketplace + Open VSX; playground ve doküman dağıtımı.
- **Güvenlik ayarları:** 2FA zorunlu, imzalı commit (opsiyonel), secret scanning, code scanning (CodeQL), `SECURITY.md` özel raporlama.

### 21.2 Lisans

**Öneri: `MIT OR Apache-2.0` çift lisansı** (Rust modeli) — derleyici, çalışma zamanı, standart kütüphane, araçlar ve Cantle UI dahil tüm resmi kod için. Dokümanlar `CC BY 4.0`.

- **Neden:** Sistem programlama topluluğunun en aşina olduğu, şirket dostu, patent koruması olan (Apache-2.0) ve C/C++/Rust/BSD kütüphaneleriyle uyumlu model. GPL/AGPL seçilmez: benimsenmeyi ve köprü kurmayı zorlaştırır. MPL seçilmez: dosya düzeyi copyleft, sistem topluluğunda sürtünme yaratır.
- **Katkı:** CLA yoktur; **DCO** (Developer Certificate of Origin) imzası zorunludur; telif hakkı devri istenmez. Bu, katkıcıların kendi telifini korur ve projenin lisansını değiştirmeyi zorlaştırır (güven verir).
- **Marka:** Kod lisansı markayı kapsamaz; `TRADEMARK.md` "Cantle" adı ve logosunun kullanımını düzenler (uyumlu kullanım serbest, ürün adı olarak izin gerekir).

### 21.3 Yönetişim

- **0.x dönemi:** Proje sahibi (BDFL) + bakımcılar ekibi. Kararlar `decisions/` klasöründeki ADR'lerde ve `rfcs/` arşivinde kayıtlıdır. Katılım merdiveni: katkıcı → gözden geçiren (reviewer) → bakımcı (maintainer).
- **RFC süreci:** Şablon (`rfcs/0000-template.md`), durumlar (taslak → FCP (10 gün son yorum dönemi) → kabul/red → uygulandı), dil değişiklikleri için zorunlu; küçük değişiklikler issue ile. Konsensüs yoksa oylama (bakımcıların 2/3'ü).
- **1.0 sonrası:** Bağımsız bir vakıf (ör. kâr amacı gütmeyen "Cantle Foundation") veya mevcut bir şemsiye vakıf; lisans değişmez; yönetişim `GOVERNANCE.md`'de yazılıdır.
- **Uyuşmazlık:** Davranış kuralları (CoC) ve yaptırım basamakları; güvenlik açıkları için özel kanal.

### 21.4 Sürüm ve kararlılık politikası

- **Sürümleme:** SemVer. 0.x'te küçük sürümler kırıcı değişiklik içerebilir (6 hafta önceden duyuru, `@deprecated` en az bir sürüm). 1.0'dan sonra kırıcı değişiklik yalnızca **edition** ile (3 yılda bir; `edition = "2026"`, `"2029"`...).
- **Sürüm treni:** stable her 6 haftada bir; beta aynı kadans; nightly günlük; güvenlik sürümleri bant dışı (out-of-band).
- **Destek:** 1.0'dan sonra son iki minor sürüm; LTS edition 18 ay.
- **Araç zinciri sabitleme:** `cantle-toolchain.toml`; `cantleup` kanalları; minimum desteklenen araç zinciri (MSRV benzeri) politikası.

---

## 22. Benimsenme: milyonlara ulaşma stratejisi

"Dil milyonlara açılacak" hedefi yalnızca teknikle değil, **dağıtımla, öğrenmeyle ve güvenle** ilgilidir. Teknik plan ne kadar iyi olursa olsun, kimse ilk 10 dakikada çalıştıramazsa kullanılmaz. Strateji altı halkadır:

**1. İlk 10 dakika kusursuz olmalı.** `curl … | sh` → `cantle new` → `cantle run` → çalışan program, toplam < 3 dakika. Kurulum sihirbazı eksikleri (C derleyicisi, linker) denetler ve açıklar. `cantle doctor` ortamı teşhis eder. Hedef: "ilk programa kadar geçen süre" < 5 dakika; bunu 0.1'den itibaren dış kullanıcılarla ölç.

**2. Vitrin demoları (her biri bir iddiayı kanıtlar):**
- **Hız:** n-body/spectral-norm'da Rust'ın %20'si içinde; `--stats` ile sıfır GC, sıfır gereksiz tahsis.
- **AI:** 50 satırda sıfırdan MLP eğitimi; 100 satırda transformer çıkarımı; `cantle add torch --from pypi` ile PyTorch modelini DLPack üzerinden kopyasız çağırma.
- **UI:** 100 satırda masaüstü uygulaması; sıcak yeniden yükleme; 10k düğüm 60 fps.
- **Web:** tek komutla `cantle deploy` (veya statik çıktı) — aynı dil ön yüz + arka yüz.
- **Kütüphaneler:** `cantle add numpy --from pypi` ve `cantle add sqlite --from c` ile üç satırda mevcut ekosistem.
- **Oyun:** 2D oyun demosu, kare bütçesi, `@hot` ile canlı kod değişimi.

**3. Öğrenme yolu:** "Cantle Kitabı" (Türkçe + İngilizce), "Cantle by Example" (100 örnek), etkileşimli playground (`play.cantle.dev`), 10 dakikalık video turu, hata indeksi. **Türkçe birincil içerik** başlangıçta avantajdır: Türkiye'deki geliştirici topluluğu, üniversiteler (bitirme projeleri, kulüpler, hackathon'lar) ilk kitle olur; İngilizce içerik paralel yürür.

**4. Topluluk:** GitHub Discussions + Discord/Matrix; ayda bir topluluk toplantısı; "Cantle Champions" (düzenli katkıcılar için tanınma); `good first issue` havuzu; köprü/şablon yazana ödül (bounty) programı (0.3+); yıllık sanal konferans (CantleConf, 0.5+).

**5. Ekosistem:** Resmi paketler (`cantle-web`, `cantle-ml`, `cantle-ui`, `cantle-game`, `cantle-tui`); "köprü ayın" (C/Python/JS kütüphaneleri için hazır köprüler); şablon galerisi (`cantle new --template ...`); kayıt defterinde "resmi" ve "doğrulanmış" rozetleri.

**6. Kurumsal:** Destek sözleşmeleri, eğitim, göç danışmanlığı (0.6+); özellikler asla ücretli sürüme kilitlenmez. Şirketlerin güvenmesi için: kararlılık politikası, güvenlik denetimi, SBOM, uzun süreli destek (LTS).

**Ölçüm (gösteriş değil, sağlık):** haftalık aktif kullanıcı, `cantle new` sayısı, kayıt defterindeki dış paket sayısı, aylık aktif katkıcı, ilk katkıdan merge'e geçen süre, 0.1→0.2'de geri dönen kullanıcı oranı, hata mesajı anlaşılırlık puanı. GitHub yıldızı bir gösterge değil, vitrin göstergesidir.

**Yapılmaması gerekenler:** "AI çağında tüm dilleri öldürecek dil" diliyle pazarlama (hayal kırıklığı üretir); benchmark'ları seçip gizlemek (topluluk anında yakalar); "her şey 1.0'da" vaadi; JavaScript/Python topluluklarını hedef alan kışkırtma. Dürüstlük, bu projenin en önemli pazarlama aracıdır: "Cantle nerede yavaş, nerede eksik" yazıları güven inşa eder.

---

## 23. İsimlendirme notu

- **Aralık 2026 kontrolü:** "Cantle" adında bir programlama dili bulunamadı. "Cantle" İngilizce bir kelimedir (eyerin arka parçası) ve soyadı olarak da kullanılır.
- **Karıştırılabilecek taraf:** **Cantle Technology Corporation** (Parrish, Florida) — API, AWS, SAP, web geliştirme ve danışmanlık yapan küçük bir yazılım şirketi. Farklı bir iş (hizmet şirketi, dil ürünü değil), ama ikisi de "yazılım" alanında; marka karışıklığı riski sıfır değil.
- **Öneriler:** (1) Tanıtımda "Cantle Programming Language" açıklayıcısını kullan; (2) GitHub organizasyonu `cantle-lang` olsun (yalnız `cantle` değil); (3) alan adı olarak `cantle.dev` veya `cantle-lang.org` (müsaitlik kontrol edilmeli; alınmışsa `cantle-language.org`); (4) onların markasına benzemeyen özgün bir logo; (5) **0.1'i herkese açmadan önce** marka araştırması: USPTO, EUIPO ve TÜRKPATENT'te 9. sınıf (yazılım) ve 42. sınıf (yazılım hizmetleri) için "Cantle"; (6) çakışma çıkarsa seçenekler: birlikte var olma (hobi ölçeğinde düşük risk), ayırt edici ek ("Cantle Language"), ya da **yeniden adlandırma** — yeniden adlandırmanın en ucuz zamanı 0.1'den öncesidir.
- **Rezerve et:** `crates.io`, PyPI, npm, Docker Hub, YouTube, X/Twitter, Bluesky, Mastodon'da `cantle`/`cantle-lang` adlarını erken al; dosya uzantısı `.cnt`, MIME `text/x-cantle`; GitHub Linguist'e dil kaydı 0.2'de.
- **Not:** Bu bir hukuki görüş değildir; ticari kullanıma geçmeden önce bir marka vekiline danışılması önerilir.

---

## 24. Riskler ve azaltma planı

| # | Risk | Olasılık | Etki | Azaltma | Erken uyarı |
|---|---|---|---|---|---|
| 1 | **Kapsam patlaması** (dil + UI + AI + oyun + köprüler) | Yüksek | Yüksek | Faz kapıları; 0.1 kapsamı dondurulmuş; her yeni fikir "sonraki sürüm" kutusuna; faz çıkış kriterleri | MVP'ye haftada 3+ yeni özellik talebi |
| 2 | **Solo/ekip tükenmesi, fon yokluğu** | Yüksek | Yüksek | 0.1'i 8–11 ayda bitirecek küçük kapsam; sponsorluk/hibe; katkıcı çekme; bus factor ≥ 2; "her hafta yayınlanabilir bir ilerleme" | 3 ay üst üste görünür ilerleme yok |
| 3 | **GC'siz ergonomi iddiasının tutmaması** (ödünç denetimi yine can sıkıcı) | Orta | Yüksek | Değer semantiği + çıkarılan ömürler + `region`; 0.2 ergonomi çalışması; gerekirse `inout` dönüşlerini ertele, sözdizimini sadeleştir | Ergonomi çalışmasında Rust'a göre kazanç < %30 |
| 4 | **Performans hedeflerinin tutmaması** | Orta | Orta | LLVM + MIR optimizasyonları; benchmark odaklı geliştirme; hedefleri dürüstçe güncelle; "kaybettiğimiz yerler" bölümü | 0.1'de n-body > 1.5x Rust |
| 5 | **Derleme sürelerinin uzaması** | Orta | Orta | `salsa` artımlı, fonksiyon düzeyinde paralellik, Cranelift debug; CI'da süre kapısı | Artımlı derleme > 1 s |
| 6 | **Ekosistem soğuk başlangıcı** | Yüksek | Yüksek | C köprüsü 0.1'de; Python 0.4'te; `cantle add --from`; resmi paketler; şablonlar; "Python'u değiştirme, köprü kur" | 0.3'te dış paket < 20 |
| 7 | **AI'da PyTorch/Mojo rekabeti** | Yüksek | Orta | Niş: dağıtım + DLPack köprüsü + biçim/türev güvenliği; "PyTorch'u yenmek" iddiası yok | Python köprüsü 0.4'te 3 ay+ gecikirse |
| 8 | **Cantle UI'ın devasalığı ve GC'siz UI zorluğu** | Yüksek | Yüksek | Arena + `Id` modeli; 25 widget; SDL3 + wgpu-native; ayrı faz/ekip; Slint/Dioxus dersleri; kapsamı daraltma seçeneği | 0.5'te 10k düğüm 60 fps tutmazsa |
| 9 | **Web'de JS/DOM hakimiyeti** | Yüksek | Orta | wasm + JS köprüsü; aynı dil full-stack değeri; SSR; dürüst kıyas | wasm merhaba dünya > 300 KB |
| 10 | **LLVM/Cranelift bağımlılığı** | Orta | Orta | Sürüm sabitleme; ince sarmalayıcı; Cranelift yedek; LLVM lisansı Apache-2.0 with LLVM exception (uyumlu) | LLVM yükseltmesi > 1 ay sürerse |
| 11 | **İsim/marka çatışması** | Düşük–Orta | Orta | `cantle-lang` org, özgün logo, tescil araştırması, gerekirse 0.1 öncesi yeniden adlandırma | Tescil itirazı |
| 12 | **Güvenlik olayı** (kayıt defteri, köprü, unsafe) | Orta | Yüksek | İmza, SLSA, `cantle audit`, kum havuzu, Miri/sanitizer, olay müdahale planı | Bağımlılık CVE'si > 7 gün açık |
| 13 | **Topluluk çatışması / yönetişim krizi** | Orta | Orta | CoC, net RFC süreci, şeffaf ADR'ler, bakımcı merdiveni | İlk 6 ayda 2+ ciddi çatışma |
| 14 | **"Milyonlara" beklentisi ile gerçek arasındaki uçurum** | Yüksek | Orta | Dürüst iletişim; sağlık metrikleri; 0.1'den sonra 6 ayda haftalık aktif kullanıcı < 100 ise geri bildirim turu | İlk 6 ay kullanıcı < 100 |
| 15 | **Teknoloji seçimi hatası** (Rust derleyici, LLVM, Cranelift) | Düşük | Yüksek | Arka uç arayüzü soyut; modüler crate'ler; erken prototip; 0.1'de hız ölçümü | 0.1'de derleyici hızı < 500 satır/hafta |
| 16 | **GPU/CUDA ekosistemi** | Yüksek | Orta | Vendor kütüphaneleri FFI; SPIR-V; CUDA 0.5; "her GPU'da her şey" iddiası yok | — |
| 17 | **Köprülerin bakım yükü** (Python/JS/JVM sürümleri) | Yüksek | Orta | Köprü başına CI matrisi; topluluk sahipliği; "resmi" köprü sayısını sınırlı tut (C, Python, JS, WASM önce) | Köprü testleri 2 hafta kırmızı |

**Durdurma/pivot kriterleri (kill criteria):** 0.1 solo tam zamanlı 15 ayda (ekip 9 ayda) çıkmazsa kapsam kesilir (önce const generics, sonra `@derive`, sonra `Map` std'den çıkar). Ergonomi çalışması Rust'a göre anlamlı kazanç göstermezse `inout`/`region` tasarımı sadeleştirilir. UI 0.5'te 60 fps tutmazsa widget sayısı azaltılır ve GPU yerine CPU rasterizer yedek planı devreye girer. Bu kriterler başarısızlık değil, **projeyi ayakta tutan frenlerdir**.

---

## 25. Karar vermen gereken açık sorular

| # | Karar | Seçenekler | Öneri | Ne zaman |
|---|---|---|---|---|
| 1 | Derleyici dili | Rust / C++ / Zig / Swift | **Rust** | Phase 0 |
| 2 | Sözdizimi stili | Bloklu `{}` / girintili | **Bloklu** | Phase 0 |
| 3 | `inout` çağrı işareti | `&x` / `inout x` | **`&x`** | Phase 0 |
| 4 | Bellek modeli | GC'siz (öneri) / GC'li / hibrit | **GC'siz** (kesinleşti) | — |
| 5 | Lisans | MIT+Apache / MPL / GPL | **MIT OR Apache-2.0** | Phase 0, herkese açılmadan önce |
| 6 | İsim | Cantle / alternatif | **Cantle** (tescil araştırması sonrası) | Phase 0 |
| 7 | İlk platformlar | 3 OS / önce Linux | **3 OS** (geliştirme Linux'ta) | Phase 0 |
| 8 | Paket kayıt defteri | Kendi sunucu / yalnız git | **0.1: git+yol; 0.2: kendi kayıt defteri** | 0.2 |
| 9 | Efekt adları ve kapsamı | `async`, `grad`, `io` | **`async` (0.3), `grad` (0.4), `io` (0.5 değerlendirme)** | 0.2 |
| 10 | Self-hosting | Erken / 1.x | **1.x deneysel** | 1.0 |
| 11 | UI deposu | Monorepo / ayrı | **Ayrı depo (0.5)** | 0.4 |
| 12 | Topluluk dili | Yalnız EN / EN+TR | **EN birincil, TR paralel** | Phase 0 |
| 13 | Kütüphane düzeyinde döngü toplayıcı (`Gc<T>`) | Hiç / 1.x topluluk paketi | **Çekirdekte yok; 1.x'te topluluk paketi olabilir** | 1.0 |
| 14 | "Cantle UI" adı | Cantle UI / ayrı marka | **Cantle UI** | 0.5 |
| 15 | Fon modeli | Sponsorluk+hibe / risk sermayesi | **Sponsorluk + hibe + destek** (lisans açık kalır) | Phase 0 |

---

## 26. Kaynaklar

Önceki sanat ve isim kontrolü için Aralık 2026'da erişilen kaynaklar:

- Mojo 1.0 ve açık kaynak duyurusu: heise, "Mojo becomes open source – Python-like language for CPUs and GPUs", 20 Ağustos 2026 — https://www.heise.de/en/news/Mojo-becomes-open-source-Python-like-language-for-CPUs-and-GPUs-11419784.html
- Modular, "The path to Mojo 1.0" — https://www.modular.com/blog/the-path-to-mojo-1-0
- The Register, "Modular's Mojo programming language hits 1.0 milestone", 11 Ağustos 2026 — https://www.theregister.com/ai-and-ml/2026/08/12/modulars_mojo_programming_language_hits_10_milestone/5286545
- Hylo (eski Val) resmi sitesi — https://hylo-lang.org/
- Vale resmi sitesi (arşiv ve Valen duyurusu) — https://vale.dev/
- Carbon Language yol haritası — https://docs.carbon-lang.dev/docs/project/roadmap.html
- Carbon Language GitHub deposu — https://github.com/carbon-language/carbon-lang
- Zig 0.16.0 sürüm notları — https://ziglang.org/download/0.16.0/release-notes.html
- Roc'un Rust'tan Zig'e yeniden yazımı — https://www.developersdigest.tech/blog/roc-rust-to-zig-rewrite-feldman
- Roc 0.1.0 sürümü — https://www.remio.ai/post/roc-0-1-0-release-arrives-after-eight-years
- Cantle Technology Corporation — https://www.cantletech.com/ ve https://www.linkedin.com/company/cantletech

---

*Bu belge bir taslaktır: kararlar alındıkça `decisions/` klasöründe ADR'lere, dil değişiklikleri `rfcs/` klasörüne taşınır. İlk adım, Bölüm 25'teki 1–7 numaralı kararları vermek ve Phase 0'ın ilk RFC'si olan "Cantle Dil Referansı Taslağı"nı yazmaktır.*
