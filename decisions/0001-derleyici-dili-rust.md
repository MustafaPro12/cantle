# ADR 0001: Derleyicinin Rust ile Yazılması

- **Durum:** Kabul edildi
- **Tarih:** 27 Aralık 2026
- **İlgili:** Proje Planı Bölüm 13.1, 25 (karar 1 ve 10), Risk 15

## Bağlam

Cantle'nin derleyicisi, çalışma zamanı, araç zinciri (CLI, LSP, biçimlendirici, lint, dokümantasyon) ve standart kütüphane için bir uygulama dili seçilmesi gerekiyordu. Dilin kendisi henüz yoktur; yani derleyiciyi Cantle ile yazmak (self-hosting) başlangıçta mümkün değildir. Aday diller Rust, C++, Zig, Swift, OCaml ve Go olarak değerlendirildi.

Belirleyici kısıtlar şunlardı: derleyici yazımını aylar kazandıracak olgun parçalar (artımlı sorgu motoru, kayıpsız sözdizimi ağacı, LSP çatısı, LLVM bağları, JIT), derleyicinin kendi bellek güvenliği (derleyicideki bir bellek hatası kullanıcıya "yanlış derlenmiş program" olarak yansır), katkıcı havuzu ve araç zincirinin olgunluğu. Ayrıca Roc'un Rust'tan Zig'e yeniden yazımı (~300 bin satır, 487 gün) ders alınması gereken bir uyarıydı: sorun dil değil, mimariydi (monolitik, yavaş artımlılık).

## Karar

1. **Derleyici, çalışma zamanı ve araç zinciri Rust ile yazılır.** Rust workspace'i `compiler/` altında küçük, bağımsız crate'lere bölünür (`cantle-lexer`, `cantle-parser`, `cantle-syntax`, `cantle-hir`, `cantle-types`, `cantle-borrow`, `cantle-effects`, `cantle-mir`, `cantle-opt`, `cantle-const-eval`, `cantle-diagnostics`, `cantle-db`, kod üretim crate'leri, `cantle-cli`, `cantle-lsp`, `cantle-fmt`, `cantle-lint`, `cantle-doc`, `cantle-test`, `cantle-bench`, `cantle-bindgen`, `cantle-abi`). Çalışma zamanı `cantle-rt` ayrı bir Rust crate'i olarak C ABI sunar.
2. **Arka uçlar hazır alınır:** LLVM (release ve tüm yerel hedefler, wasm) `inkwell`/`llvm-sys` ile; Cranelift (debug derlemesi, JIT/REPL) doğrudan `cranelift` crate'leriyle; GPU arka ucu (0.4 SPIR-V, 0.5 CUDA/HIP) ayrı crate. Kendi arka ucumuz 1.0'a kadar yazılmaz.
3. **Artımlılık `salsa` ile, sözdizimi `rowan` tarzı kayıpsız CST ile, LSP `tower-lsp` ile yapılır.** Her analiz bir sorgudur (`parse(file)`, `type_of(fn)`, `mir_of(fn)`); girdi değişmezse sonuç önbellekten gelir. IR'ler ömür serpiştirmek yerine **arena + indeks** (`la_arena` tarzı) ile tasarlanır; böylece Rust'ın ödünç denetleyicisiyle boğuşulmaz.
4. **Paralellik fonksiyon düzeyinde `rayon` ile yapılır**; çıktı (tanı sırası, kod üretimi, ikili) deterministiktir.
5. **Self-hosting 1.0'ın hedefi değildir.** Yol: 0.1'den itibaren standart kütüphane ve araçlar Cantle ile yazılır (dogfooding); 1.x'te "Cantle ile yazılmış Cantle derleyicisi" (stage 1) deneysel olarak eklenir; Rust derleyicisi (stage 0) referans olarak kalır.

## Sonuçlar

**Olumlu:**

- `salsa`, `rowan`, `tower-lsp`, `inkwell`, `cranelift`, `wasmtime`, `unicode-*`, `rustc_apfloat` gibi olgun parçalar aylar kazandırır.
- Rust'ın bellek güvenliği, derleyicinin kendi hata sınıfını (use-after-free, veri yarışı) ortadan kaldırır; `cargo test`, `cargo fuzz`, `cargo bench`, `rustfmt`, `clippy` hazır gelir.
- Sistem programlama yapabilen, Rust bilen geniş bir katkıcı havuzu vardır; yeni bir dilin derleyicisine katkı için en düşük giriş bariyeri budur.
- LLVM'in Apache-2.0 with LLVM exception lisansı, projenin `MIT OR Apache-2.0` lisansıyla uyumludur.

**Olumsuz ve bedeller:**

- Rust'ın derleme süresi uzundur. Önlem: küçük crate'ler, `salsa` ile artımlılık, `cargo check` döngüsü, CI'da süre kapısı.
- Katkıcıların Rust bilmesi gerekir; "Cantle geliştiricisi" olmak isteyen biri iki dil öğrenir (Cantle + derleyici Rust'ı). Bu, 1.x'teki deneysel self-hosting'e kadar sürer.
- İki dilin bağımlılık ve araç zinciri bakımı (Rust toolchain sabitleme, `rust-toolchain.toml`) ayrı bir yüktür.
- Roc'un yeniden yazımı gösterdiği gibi mimari hatalar dil seçiminden daha pahalıdır. Bu yüzden derleyici baştan sorgu tabanlı ve modüler kurgulanır; monolitik yapıdan kaçınılır.

**İzleme:** Risk 15'in erken uyarısı: 0.1'de derleyici hızı < 500 satır/hafta ise teknoloji seçimi gözden geçirilir. LLVM yükseltmesi > 1 ay sürerse ince sarmalayıcı ve sürüm sabitleme devreye girer; Cranelift yedek arka uçtur.

## Alternatifler

- **C++:** Hız ve ekosistem (LLVM doğal); ama bellek güvenliği yok, derleme süreleri uzun, araç zinciri ve paket yönetimi parçalı. Derleyicideki bellek hataları doğrudan yanlış derlemeye yol açar. Reddedildi.
- **Zig:** Basit ve hızlı derlenir; ama derleyici altyapısı (salsa, rowan, tower-lsp, inkwell eşdeğerleri) olgun değil, dil hâlâ 1.0 öncesi (0.16) ve katkıcı havuzu küçük. Reddedildi.
- **Swift:** Hylo'nun derleyicisi Swift ile yazılmıştır; ancak platformlar arası araç zinciri ve sunucu ekosistemi Rust kadar olgun değil. Reddedildi.
- **OCaml:** Derleyici yazmak için mükemmel (Haskell/OCaml geleneği); ama katkıcı havuzu ve sistem programlama ekosistemi Rust'a göre dar. Reddedildi.
- **Go:** Basit ve hızlı derlenir; ama toplam tipler, desen eşleme, güçlü generikler ve sıfır maliyetli soyutlamalar yok; derleyici yazımı için yetersiz. Reddedildi.
- **Baştan Cantle ile yazmak (self-hosting):** "Kendi ekmeğini yeme" açısından cazip; ama dil yokken derleyici yazılamaz; bootstrapping için önce bir stage 0 gerekir. 1.x'e ertelendi.
- **Mevcut bir derleyici çatısı (GCC, LLVM ön yüzü, MLIR) üzerine doğrudan yazmak:** LLVM'i arka uç olarak kullanmak zaten karardır; ön yüzü başka bir çatının içine gömmek Cantle'nin tanı ve sözdizimi kontrolünü kısıtlar. Reddedildi.
