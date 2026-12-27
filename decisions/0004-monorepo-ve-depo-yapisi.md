# ADR 0004: Monorepo ve Depo Yapısı

- **Durum:** Kabul edildi
- **Tarih:** 27 Aralık 2026
- **İlgili:** Proje Planı Bölüm 20, 21.1, 25 (karar 11); ADR 0001

## Bağlam

Cantle'nin çekirdeği birbirine sıkı bağlıdır: derleyici yeni bir sözdizimi kuralı eklediğinde dil referansı, uyumluluk testleri, tanı kodları, LSP, biçimlendirici ve standart kütüphane aynı değişiklikte güncellenmelidir. Bu değişiklikler ayrı depolara bölünürse her biri ayrı PR, ayrı sürüm ve sürüm uyumsuzluğu üretir; "derleyici 0.3, stdlib 0.2" gibi kırılgan bir matris doğar. Öte yandan Cantle UI, Cantle ML, oyun ve web gibi üst katman paketleri kendi hızlarında sürümlenir ve kendi bakımcı ekiplerini ister; bunların çekirdekle aynı depoda yaşaması derlemeyi ağırlaştırır.

## Karar

1. **Çekirdek tek bir monorepoda yaşar: `cantle-lang/cantle`.** İçerik: `compiler/` (Rust workspace'i; `cantle-lexer`'den `cantle-abi`'ye kadar tüm crate'ler), `runtime/` (`cantle-rt`), `stdlib/` (`core`, `alloc`, `std`, `test`), `bridges/` (c, cpp, py, js, rust, jvm, dotnet, wasm), `tools/` (`cantleup`, `vscode-cantle`, `tree-sitter-cantle`, `playground`, `xtask`), `tests/` (conformance, ui, integration, fuzz, diff), `benchmarks/`, `examples/`, `docs/` (book, reference, error-index, internals), `rfcs/` (0000-template.md, accepted/, rejected/), `decisions/`, `.github/`. Kökte `Cargo.toml`, `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml` ve yönetişim/lisans dosyaları bulunur.
2. **Resmi üst katman paketleri ayrı depolarda yaşar:** `cantle-ui` (0.5'te ayrılır), `cantle-ml`, `cantle-game`, `cantle-web`, `cantle-tui`, `cantle-registry`, `website`, `awesome-cantle` ve büyük `examples`. Bunlar ayrı sürüm çizelgesi ve bakımcı ekibi gerektirdiği için ayrıdır; derleyiciye bağımlılıkları sürümlü paket olarak kayıt defterinden gelir, git alt modülü veya yol bağımlılığı kullanılmaz.
3. **Dal ve etiket düzeni:** `main` korumalıdır; sürümler `release/0.1`, `release/0.2` gibi bakım dallarında tutulur; sürüm etiketleri `v0.1.0` biçimindedir; nightly `nightly` etiketiyle yayınlanır; sürüm notları `git-cliff` ile Conventional Commits geçmişinden üretilir.
4. **Sürüm treni:** stable her 6 haftada bir, beta aynı kadansla, nightly günlük; güvenlik sürümleri bant dışında (out-of-band) çıkar. SemVer kullanılır; 0.x'te küçük sürümler kırıcı değişiklik içerebilir (6 hafta önceden duyuru ve en az bir sürüm `@deprecated`). 1.0'dan sonra kırıcı değişiklik yalnızca edition ile yapılır.
5. **Katkı kuralları:** Conventional Commits + DCO (`Signed-off-by`), `CODEOWNERS`, `main`'de zorunlu inceleme, zorunlu CI, doğrusal geçmiş ve merge queue; Dependabot; sürüm taslağı. RFC'ler `rfcs/` altında, mimari kararlar `decisions/` altında ADR olarak kaydedilir.

## Sonuçlar

**Olumlu:**

- Dil, derleyici, standart kütüphane, araçlar ve testler tek commit'te atomik güncellenir; sürüm uyumsuzluğu oluşmaz.
- Tek CI yapılandırması, tek `Cargo.lock`, tek sürüm etiketi; katkıcı tek depoyu klonlayıp her şeyi çalıştırabilir.
- RFC, ADR, test ve doküman değişikliği aynı PR'da görünür; inceleme kolaylaşır.
- Üst katman paketleri kendi hızlarında sürümlenir; çekirdek ekibi UI/ML bakımıyla yavaşlamaz.

**Olumsuz ve bedeller:**

- Depo ve CI süresi büyür (derleyici Rust, stdlib Cantle, köprüler çok dilli). Önlem: `salsa` ile artımlı derleme, `sccache` + Cargo önbelleği, etkilenen crate'lere göre CI seçimi, nightly fuzz/bench ayrı iş.
- Erişim denetimi depo düzeyindedir; UI veya ML ekibine verilen yazma yetkisi tüm çekirdeği kapsar. `CODEOWNERS` ve dal korumaları bunu hafifletir; gerekirse ayrı depo kararı gözden geçirilir.
- Monorepo tek sürüm taşır; bir crate'teki kırıcı değişiklik diğerlerini de etkiler ve sürüm trenini bloke edebilir.
- Ayrı depolara geçiş (örneğin `cantle-ui` 0.5'te) git geçmişi taşıma ve sürümleme kurulumu gerektirir; zamanı gelmeden ayrılmamalıdır.
- Büyük ikili varlıklar (örnek veri kümeleri, altın görüntüler) depoyu şişirebilir; Git LFS veya harici depolama gerekebilir.

## Alternatifler

- **Baştan çoklu depo (polyrepo):** Her bileşen ayrı sürümlenir; bağımsız ekipler için temizdir, ama dil değişiklikleri çok depolu PR zincirine dönüşür ve sürüm uyumsuzluğu doğar. Reddedildi.
- **Yalnızca derleyici ve çalışma zamanını ayırmak:** Runtime ABI'si sık değişir; ayrı sürümleme ABI kaymasına yol açar. Reddedildi.
- **Sonsuza dek tek monorepo:** UI, ML ve oyun gibi ağır ve farklı kadanslı paketler çekirdek CI'ını ve sürüm trenini boğar. Zamanı gelince ayrı depoya geçilmesi seçildi. Reddedildi.
- **Git alt modülleri veya yol bağımlılıklarıyla üst katman paketleri:** Sürümleme ve kayıt defteri paketleme modeliyle çelişir; kullanıcı `cantle add` ile aynı yoldan almaz. Reddedildi.
- **GitHub organizasyonu dışında (ör. bağımsız hesap) barındırma:** Organizasyon ve `cantle-lang` adı marka kararıyla (ADR 0005) birlikte seçildi. Reddedildi.
