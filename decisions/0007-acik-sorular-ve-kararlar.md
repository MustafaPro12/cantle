# ADR 0007: Açık Sorular ve Kararlar — Planın 25. Bölümünün Kapatılması

- **Durum:** Kabul edildi
- **Tarih:** 27 Aralık 2026
- **İlgili:** Proje Planı Bölüm 1 ("Şimdi alınması gereken 6 karar"), Bölüm 25 (15 karar), Bölüm 7.3, 11.1, 13.1, 14.1, 19.4, 21.2, 22, 23; ADR 0001–0006; Dil Referansı Bölüm 18.2 (`S-01…S-42`); [`docs/reference/Acik-Sorular-Kararlari.md`](../docs/reference/Acik-Sorular-Kararlari.md)

## Bağlam

Proje Planı iki listede karar bekleyen sorular bırakıyordu: Bölüm 1'de "şimdi alınması gereken 6 karar" ve Bölüm 25'te seçenekleri ve önerileriyle 15 karar satırı. Bu satırların bir kısmı ilk ADR'lerle kapatılmıştı (derleyici dili, bellek modeli, lisans, depo yapısı, ad, 0.1 kapsamı); geri kalanlar açık duruyordu ve her biri 0.1'in takvimini, kapsamını ya da topluluk kararlarını doğrudan etkiliyordu. Açık kalan bir soru, 0.1 kapsamını ve dokümantasyonu belirsiz bırakır: plan kendi kapanışında "ilk adım, Bölüm 25'teki 1–7 numaralı kararları vermek" diyor.

Proje sahibi 27 Aralık 2026'da bu soruların seçimini devretti ("Hangisini daha iyi olarak kabul ediyorsan artık öyle devam et"). Bu ADR, Bölüm 25'in tamamını kapatır ve her soru için planın kendi önerdiği seçeneği kayda geçirir. Öneri bir erteleme ise ("0.1'de kapalı, 0.2'de karar" gibi) erteleme aynen yazılır; öneri bir koşul taşıyorsa koşul korunur.

Planın 25. bölüm tablosu bu yazımda 15 satır içerir. İlk 13 satır dil, lisans, platform ve topluluk sorularıdır; 14. satır ("Cantle UI" adı) ve 15. satır (fon modeli) aynı tabloda yer alan iki ek karardır ve aynı yöntemle kapatılmıştır. Ayrıca dil referansının 18.2 bölümündeki 42 açık soru (`S-01…S-42`) bu ADR'nin eki olan karşılaştırma tablosunda kapatılmıştır.

## Karar

### Karar tablosu

| # | Soru | Karar | Dayanak | Gözden geçirme |
|---|---|---|---|---|
| 1 | Derleyici dili | Rust | ADR 0001; Plan §13.1 | 0.1 (Risk 15) |
| 2 | Sözdizimi stili | Bloklu `{ }`, noktalı virgül yok | Plan §5.2 | — |
| 3 | `inout` çağrı işareti | `&x` | Plan §5.3 | 0.2 ergonomi çalışması |
| 4 | Bellek modeli | GC'siz (kesinleşti) | ADR 0002 | — |
| 5 | Lisans | `MIT OR Apache-2.0` | ADR 0003 | — |
| 6 | Ad | Cantle (marka araştırması koşuluyla) | ADR 0005 | 0.1 öncesi |
| 7 | İlk platformlar | 3 OS (geliştirme Linux'ta) | Plan §11.1, §19.1 | 0.2 (Tier 2) |
| 8 | Paket kayıt defteri | 0.1: git + yol; 0.2: kendi kayıt defteri | Plan §14.1 | 0.2 |
| 9 | Efekt adları ve kapsamı | `async` (0.3), `grad` (0.4), `io` (0.5'te değerlendirme) | Plan §7.3 | 0.3, 0.5 |
| 10 | Self-hosting | 1.x'te deneysel | ADR 0001 | 1.0 |
| 11 | UI deposu | Ayrı depo (`cantle-ui`, 0.5) | ADR 0004 | 0.4 sonu |
| 12 | Topluluk dili | EN birincil, TR paralel | Plan §22, §25 | 0.1, 1.0 |
| 13 | `Gc<T>` | Çekirdekte yok; 1.x'te topluluk paketi olabilir | ADR 0002 | 1.0 |
| 14 | "Cantle UI" adı | Cantle UI (ayrı marka yok) | ADR 0005 | 0.5 |
| 15 | Fon modeli | Sponsorluk + hibe + destek | Plan §19.4 | Phase 0 sonu, 0.1, 1.0 |

### 1. Derleyici dili — Rust

- **Karar:** Derleyici, çalışma zamanı ve araç zinciri Rust ile yazılır; arka uçlar LLVM (release) ve Cranelift (debug/JIT); self-hosting 1.x'e kadar hedef değildir (ADR 0001).
- **Gerekçe:** `salsa`, `rowan`, `tower-lsp`, `inkwell`, `cranelift` gibi olgun parçalar aylar kazandırır; derleyicideki bir bellek hatası kullanıcıya "yanlış derlenmiş program" olarak yansıyacağı için Rust'ın güvenliği doğrudan ürün kalitesidir; katkıcı havuzu geniştir (Plan §13.1).
- **Sonuçlar:** Hızlı başlangıç, hazır test ve fuzz altyapısı; buna karşılık katkıcı iki dil öğrenir (Cantle + Rust) ve Rust'ın derleme süresiyle yaşanır. İzleme: 0.1'de derleyici hızı 500 satır/haftanın altında kalırsa teknoloji seçimi yeniden bakılır (Risk 15).
- **Gözden geçirme:** 0.1 çıkışı.

### 2. Sözdizimi stili — bloklu `{ }`

- **Karar:** Bloklar `{ }` ile yazılır; noktalı virgül yoktur, deyimleri satır sonu ayırır (T-10). Girinti anlam taşımaz; `cantle fmt` tek doğru biçimi zorlar (Plan §5.2, §14.2).
- **Gerekçe:** C/JS/Rust aşinalığı; kopyala-yapıştırdan doğan girinti hataları olmaz; biçimlendiricinin yapılandırmasız "tek biçim" ilkesiyle uyumludur.
- **Sonuçlar:** Satır sonu kuralı ve devam satırı belirsizliklerinin dilbilgisinde açıkça çözülmesi gerekir (referans §2.7, §3.3). Python'a alışkın kullanıcılar için blok işaretleri ve parantezler fazlalık gibi görünür.
- **Gözden geçirme:** Yok; 1.0'dan sonra yalnızca edition ile değişebilir.

### 3. `inout` çağrı işareti — `&x`

- **Karar:** Değiştirilebilir ödünç çağrı yerinde `&x` ile verilir (`ekle(&tampon, 1)`). `let` (salt-okunur) parametrelerde `&` isteğe bağlıdır ve biçimlendirici onu yazmaz. `inout x` çağrı biçimi kullanılmaz.
- **Gerekçe:** Değiştirme niyeti çağrı yerinde görünür olur; parametre modu (`inout`) ile çağrı işareti birbirini tekrar etmez; `&` Rust/C++ okuyucusuna tanıdıktır. `&` yalnızca bir çağrı işaretidir; tür sistemine `&T` gibi ikinci bir ödünç yazımı getirmez (referans §5.7).
- **Sonuçlar:** C/C++'ın adres alma (`&`) kullanımıyla karışabilir. Ayrı ödünç türü yazımı olmadığı için ödüncü bir değişkende tutmak seyrek ve taslaktır. `inout`/`region` tasarımı 0.2 ergonomi çalışmasında ölçülür; Rust'a göre kazanç %30'un altında kalırsa sadeleştirilir (ADR 0002, Plan §24).
- **Gözden geçirme:** 0.2 ergonomi çalışması.

### 4. Bellek modeli — GC yok (kesinleşti)

- **Karar:** Cantle'de çöp toplayıcı yoktur; bu sonradan kapatılabilir bir özellik değil, dilin temelidir (ADR 0002). Değer semantiği varsayılandır; bellek `let`/`inout`/`sink`, çıkarılan ömürler, `Box`, `Shared`/`Weak`, `region` (0.2), `@noalloc` doğrulaması ve `unsafe` bloklarıyla yönetilir.
- **Gerekçe:** Oyun kare bütçesi, ses, düşük gecikmeli sunucu, wasm/edge, gömülü ve GPU çekirdekleri GC duraklamasını affetmez; GC'sizlik Cantle'nin hız ve öngörülebilirlik iddiasının kaynağıdır (Plan §6.1).
- **Sonuçlar:** Sıfır GC duraklaması, öngörülebilir bellek, küçük çalışma zamanı. Bedeli döngüsel grafiklerde tasarım disiplini (`Weak` ya da arena + `Id`) ve paylaşılan değiştirilebilir durumda `Mutex`/aktör zorunluluğudur.
- **Gözden geçirme:** Yok (kesinleşti); ergonomi ölçümü 0.2'de yapılır.

### 5. Lisans — `MIT OR Apache-2.0`

- **Karar:** Kod `MIT OR Apache-2.0` çift lisansıyla, dokümanlar `CC BY 4.0` ile dağıtılır; CLA yoktur, DCO vardır; marka lisanstan ayrıdır (ADR 0003).
- **Gerekçe:** Sistem programlama topluluğunun alıştığı, şirket dostu ve patent korumalı model; C/C++/Rust/BSD kütüphaneleriyle köprü kurmayı hukuken zorlaştırmaz (Plan §21.2).
- **Sonuçlar:** Katkıcı telifini korur, proje tek taraflı lisans değiştiremez. Buna karşılık yeniden lisanslama pratikte imkânsızdır ve DCO denetimi CI'da ek bir adımdır.
- **Gözden geçirme:** Yok.

### 6. Ad — Cantle

- **Karar:** Dilin adı Cantle'dır; GitHub organizasyonu `cantle-lang`, alan adı `cantle.dev`, dosya uzantısı `.cnt` olur. 0.1 herkese açılmadan önce USPTO, EUIPO ve TÜRKPATENT'te marka araştırması yapılır; çakışma çıkarsa sırasıyla birlikte var olma, "Cantle Language" eki ya da yeniden adlandırma değerlendirilir (ADR 0005).
- **Gerekçe:** Kısa, okunuşu kolay ve Aralık 2026 kontrolünde bir programlama dili tarafından kullanılmıyor; aynı adlı hizmet şirketiyle karışıklık ayırt edici kimlikle (organizasyon adı, açıklayıcı ek, özgün logo) yönetilir (Plan §23).
- **Sonuçlar:** Marka araştırması ve ad rezervasyonu 0.1 öncesine iş yükü koyar. Araştırma çakışma gösterirse yeniden adlandırmanın maliyeti 0.1'den sonra çok daha yüksek olur.
- **Gözden geçirme:** 0.1 öncesi marka araştırması.

### 7. İlk platformlar — üç işletim sistemi

- **Karar:** 0.1 üç işletim sistemini Tier 1 olarak hedefler: `x86_64-pc-windows-msvc`; `x86_64-apple-darwin` ve `aarch64-apple-darwin`; `x86_64-unknown-linux-gnu` (glibc) ve `x86_64-unknown-linux-musl`. Geliştirme Linux'ta yapılır, çapraz derleme yerleşiktir. `aarch64-unknown-linux-gnu`, `wasm32-wasi` ve `wasm32-web` Tier 2 olarak 0.2'ye kalır (Plan §11.1).
- **Gerekçe:** "Tek dille üç işletim sisteminde çalışan ikili" 0.1 vitrininin parçasıdır; C FFI (SQLite) ve CLI demosu üç platformda sınanmadan 0.1'in iddiası kanıtlanmış sayılmaz.
- **Sonuçlar:** CI matrisi üç işletim sistemini kapsar; Windows ABI'si ve UTF-16 dönüşümleri, macOS imzalama/notarization adımları 0.1'in işi olur. Yalnızca Linux'la başlamaya göre daha fazla platform işi vardır.
- **Gözden geçirme:** 0.2 (Tier 2 hedefleri).

### 8. Paket kayıt defteri — 0.1'de git + yol, 0.2'de kendi kayıt defteri

- **Karar:** 0.1'de bağımlılıklar yalnızca yol ve git bağımlılığıdır; kayıt defteri (`pkg.cantle.dev`: seyrek dizin + CDN, değişmez tarball'lar, imza, geri çekme) 0.2'de açılır. `Cantle.toml` ve tek kilit dosyası `Cantle.lock` 0.1'den itibaren vardır (Plan §14.1).
- **Gerekçe:** Kayıt defteri isim sahipliği, imza, kötü amaçlı yazılım taraması ve güvenilir yayınlama gibi işletme yükü getirir; 0.1'in kapsamı dilin çekirdeğiyle sınırlıdır (ADR 0006).
- **Sonuçlar:** 0.1 kullanıcıları paket paylaşımı için git URL'si kullanır. Köprülü yabancı paketler (`source = "pypi"`, `source = "c"`) kayıt defteriyle birlikte anlam kazanır.
- **Gözden geçirme:** 0.2 başlangıcı.

### 9. Efekt adları ve kapsamı

- **Karar:** 0.1'de efekt yoktur. Efekt adları `async` (0.3), `grad` (0.4) ve değerlendirme aşamasında `io` (0.5) olarak belirlenmiştir; `@noalloc` bir efekt değil, özniteliktir (Plan §7.3).
- **Gerekçe:** Efekt sistemi tür sisteminin en pahalı ve en çok tartışılan parçasıdır; dilin çekirdeği oturmadan eklenmez. `async` eşzamanlılıkla (0.3), `grad` AI fazıyla (0.4) birlikte gelir; `io`'nun test edilebilirlik kazancının maliyetine değip değmediği 0.5'te ölçülür.
- **Sonuçlar:** 0.1–0.2 kodunda efekt imzası yoktur. 0.3'te `async` eklenirken çağıran fonksiyonların imzaları da değişir (0.x'te kırıcı değişiklik, 6 hafta önceden duyuruyla). `io` efekti eklenmezse dosya/ağ erişimi imzada görünmez.
- **Gözden geçirme:** 0.3 (`async`), 0.5 (`io` kararı).

### 10. Self-hosting — 1.x'te deneysel

- **Karar:** Self-hosting 1.0'ın hedefi değildir. 0.1'den itibaren standart kütüphane ve araçlar Cantle ile yazılır (dogfooding); 1.x'te Cantle ile yazılmış derleyici (stage 1) deneysel olarak eklenir, Rust derleyicisi (stage 0) referans olarak kalır (ADR 0001).
- **Gerekçe:** Self-hosting bir amaç değil, olgunluk göstergesidir; erken zorlanırsa hız keser (Plan §13.1).
- **Sonuçlar:** Derleyiciye katkı iki dil bilmeyi gerektirmeye devam eder; buna karşılık dilin kendi kendine yeterliliği standart kütüphane ve araçlarla erken sınanır.
- **Gözden geçirme:** 1.0.

### 11. UI deposu — ayrı depo (0.5)

- **Karar:** `cantle-ui` çekirdekten ayrı bir depoda yaşar ve 0.5'te ayrılır; derleyiciye bağımlılığı sürümlü paket olarak kayıt defterinden gelir, git alt modülü veya yol bağımlılığı kullanılmaz (ADR 0004).
- **Gerekçe:** UI kendi hızında sürümlenir ve kendi bakımcı ekibini ister; çekirdeğin CI'ını ve sürüm trenini boğmamalıdır (Plan §20).
- **Sonuçlar:** UI 0.5'e kadar ayrı depo açılmaz; ayrılma anında git geçmişi taşıma ve sürümleme kurulumu yapılır. `cantle-ui` kayıt defterinde "resmi" rozetiyle yayınlanır (Plan §15.3).
- **Gözden geçirme:** 0.4 sonu (0.5 planlaması).

### 12. Topluluk dili — EN birincil, TR paralel

- **Karar:** Projenin kanonik dili İngilizcedir: README, RFC'ler, ADR'ler, dil referansı ve Cantle Kitabı İngilizce yürür, Türkçe sürümler paralel güncellenir. İlk benimseme döneminde Türkçe içerik öncü olabilir (Plan §22.3).
- **Gerekçe:** Uluslararası katkı, kayıt defteri ve ekosistem İngilizce yürür; ilk kitle Türkiye'deki geliştirici topluluğu ve üniversiteler olduğu için Türkçe içerik erken dönemde avantaj sağlar (Plan §22, §25).
- **Sonuçlar:** İki dilli dokümantasyon kalıcı bir çeviri yükü getirir ve sürümler arasında kayma riski taşır; terim sözlüğü (referans §19) bu yükü azaltır. Bu ADR ve mevcut taslaklar Türkçedir; İngilizce kanonik sürüm 0.1 öncesinde hazırlanır.
- **Gözden geçirme:** 0.1 (Kitap EN + TR), 1.0.

### 13. `Gc<T>` — çekirdekte yok, 1.x'te topluluk paketi olabilir

- **Karar:** Kütüphane düzeyinde döngü toplayıcı (`Gc<T>`) çekirdekte ve standart kütüphanede yoktur; 1.x'te topluluk paketi olarak yazılabilir. Dilin tür sistemi ve standart kütüphanesi ona bağımlı olmaz (ADR 0002).
- **Gerekçe:** "Sonra GC ekleriz" bir tasarım seçeneği değildir; `Gc<T>` topluluk paketi olarak yazılsa bile dilin bellek modelini değiştirmez, yalnızca onun üzerine kurulur.
- **Sonuçlar:** GC isteyen kullanıcılar 1.x'e kadar `Shared`/`Weak` ve `region` ile çalışır. Topluluk paketi ancak kayıt defteri (0.2) ve kararlı bir tür sistemi (1.0) sonrasında anlamlı olur.
- **Gözden geçirme:** 1.0.

### 14. "Cantle UI" adı — Cantle UI

- **Karar:** Arayüz araç seti "Cantle UI" adıyla yayınlanır; ayrı bir marka oluşturulmaz. Paket ve depo adı `cantle-ui` olur.
- **Gerekçe:** ADR 0005'in marka disipliniyle uyumludur: tek ad altında tanınırlık sağlar, ayrı marka için hukuki araştırma ve tescil maliyetinden kaçınır; UI zaten dilin ayrılmaz parçası olarak konumlanır (Plan §12.7).
- **Sonuçlar:** UI'nin başarısı da başarısızlığı da dilin adına yazılır. "Cantle UI" ayrı bir ürün gibi pazarlanacaksa bu karar yeni bir ADR ister. Olası ad karışıklığı Cantle Technology Corporation ile sınırlı kalır.
- **Gözden geçirme:** 0.5 (UI 0.1 yayını).

### 15. Fon modeli — sponsorluk + hibe + destek

- **Karar:** Proje sponsorluk (GitHub Sponsors, Open Collective), araştırma hibeleri (NLnet, Sovereign Tech Fund gibi Avrupa programları; uygunluk araştırılacak), kurumsal sponsorluk ve 1.0 sonrası destek/eğitim sözleşmeleriyle fonlanır. Lisans tabanlı gelir modeli yoktur; kod `MIT OR Apache-2.0` kalır (ADR 0003, Plan §19.4).
- **Gerekçe:** Açık lisanslı bir dil ve araç zinciri için risk sermayesi, lisans veya yol haritası üzerinde değiştirme baskısı getirir; hibe ve sponsorluk bu bağımsızlığı korur.
- **Sonuçlar:** Gelir öngörülemez ve yavaştır; hibe başvuruları rekabetçidir ve zaman alır. Planın 3–4 kişilik ekip senaryosu bu gelirle ancak kademeli kurulabilir; solo senaryo bu yüzden gerçekçi varsayılandır (Plan §19.4).
- **Gözden geçirme:** Phase 0 sonu (ilk hibe başvurusu), 0.1 yayını, 1.0 sonrası.

### Bölüm 1'deki altı kararın eşlemesi

| Bölüm 1'deki karar | Nerede kayıtlı |
|---|---|
| 1. Derleyici dili: Rust | ADR 0001; bu ADR karar 1 |
| 2. Bellek modeli: GC yok | ADR 0002; bu ADR karar 4 |
| 3. Efekt sistemi: 0.1'e girmez; `async` 0.3, `grad` 0.4 | Bu ADR karar 9 |
| 4. Lisans: `MIT OR Apache-2.0` | ADR 0003; bu ADR karar 5 |
| 5. Ad ve kurumsal kimlik: Cantle | ADR 0005; bu ADR karar 6 |
| 6. İlk sürüm kapsamı: 0.1 "Kıvılcım" | ADR 0006 |

### Dil referansının açık soruları

Dil referansının 18.2 bölümü `S-01…S-42` numaralı 42 açık soruyu listeler. Bu soruların tamamı, bu ADR'nin eki olan [`docs/reference/Acik-Sorular-Kararlari.md`](../docs/reference/Acik-Sorular-Kararlari.md) dosyasında karara bağlanmıştır: 42/42 soru kapandı, 4'ü ileri sürüme ertelendi (`S-08` region tutamacı, `S-24` `any` sınırları, `S-25` `Weak<T>` `Send`/`Sync`, `S-33` `Id<T>` geçersizleşmesi), 13'ü 0.1'de bir kural koyup ileride yeniden bakılmak üzere "izlemede" işaretlendi. Kararların hepsi referansın kendi öneri sütunuyla aynı yöndedir; `S-36` referansta `S-10`'a birleştirilmiş boş bir satırdır.

Referansın 18.2 tablosu bu değişiklikte düzenlenmemiştir (mevcut dosyalara dokunulmuyor). 18.1'in kuralı gereği sorular bir sonraki dokümantasyon turunda 18.2'den çıkarılıp 18.3 karar günlüğüne yazılacak; o zamana kadar karar kaydı bu ADR ve ekindeki tablodur. Referans metninde bu kararlarla çelişen üç taslak satır vardır (`S-27` için §11.8, `S-30` için §4.8, `S-29` için §7.9); bunlar ekin sonundaki düzeltme listesinde tek tek gösterilmiştir.

## Sonuçlar

**Olumlu:**

- Bölüm 25'in 15 satırı ve Bölüm 1'in 6 kararı tek kayıtta kapandı; 0.1 öncesi "karar bekliyor" listesi boş kaldı.
- Her karar planın kendi önerisiyle aynı yönde olduğu için plan, referans ve ADR'ler arasında yeni bir çelişki doğmaz.
- Ertelenen sorular (region, `any`, `Weak<T>` `Send`/`Sync`, `Id<T>` geçersizleşmesi) sürüm ve sahiplikle birlikte kayda geçti; "0.1'de kapalı" ifadeleri açıkça yazıldı.
- Her kararın bir gözden geçirme noktası var; hiçbiri "sonsuza kadar sabit" ilan edilmedi.
- Referansın açık soruları da aynı gün kapandığı için dil referansı 0.1 derleyicisine uygulanabilir bir kayda kavuştu.

**Olumsuz ve bedeller:**

- Kararlar proje sahibinin devriyle alınmıştır; topluluk tartışması yaşanmadan yürürlüğe girmiştir. Dilin kendisine dokunan kararlar RFC süreciyle değişebilir; bu ADR yalnızca yönü kaydeder.
- "0.2'de karar" diye ertelenen sorular 0.2 planlamasında yeniden açılacak; şimdi yazılan eğilim bağlayıcı değildir.
- İngilizce birincil dil kararı, mevcut Türkçe taslakların çevrilmesi için 0.1 öncesine ek iş yükü koyar.
- Hibe ve sponsorluk modeli gelir öngörülemezliği taşır; ekip büyümesi bu gelire bağlıdır.
- Topluluk dili ve fon modeli dilin kendisiyle ilgili değildir; yine de dil referansının açık sorularıyla aynı tarihte kayda geçirilmesi, karar günlüğünü tek yerde tutar.

## Alternatifler

- **Soruları 0.1'e kadar açık bırakmak:** Plan zaten "ilk adım Bölüm 25'teki kararları vermek" diyor; açık kalan her soru 0.1 kapsamını ve dokümantasyonu belirsiz bırakır. Reddedildi.
- **Her soruda planın önerisinden farklı bir seçenek seçmek:** Planın önerileri kendi gerekçeleriyle yazılmıştır; gerekçesiz sapma plan–referans–ADR üçlüsünde yeni çelişkiler üretir. Yalnızca planın kendi metniyle çelişen taslak satırlar düzeltme notuyla işaretlendi. Reddedildi.
- **Derleyici dili olarak C++, Zig veya Swift:** ADR 0001'de değerlendirildi ve reddedildi.
- **Girintili sözdizimi:** Python'a aşina kullanıcı için kısa; ama kopyala-yapıştır hataları ve biçimlendiricinin tek biçim ilkesiyle çatışan görünmez anlam taşır. Reddedildi.
- **`inout` çağrı işareti olarak `inout x`:** Parametre modunu ve çağrı yerini aynı sözcükle işaretler; `&x` daha kısa ve tanıdıktır. Reddedildi.
- **Yalnızca Linux ile başlamak:** Daha az platform işi çıkarır; ama 0.1'in "üç işletim sisteminde çalışan tek ikili" vitrini ve C FFI kanıtı zayıflar. Reddedildi.
- **0.1'de kendi kayıt defterini açmak:** Kapsamı ve işletme yükünü büyütür; 0.1'in çıkış kriterleri dilin çekirdeğine odaklıdır. Reddedildi.
- **UI için ayrı marka:** Tanınırlık ve hukuki araştırma maliyeti getirir; "Cantle UI" tek ad disiplinine uyar. Reddedildi.
- **Yalnızca İngilizce topluluk:** Çeviri yükünü kaldırır; ama ilk kitle olan Türkiye'deki geliştirici topluluğunu ve üniversiteleri dışarıda bırakır. Reddedildi.
- **Risk sermayesiyle fonlama:** Daha hızlı ekip kurar; ama lisans ve yol haritası üzerinde baskı yaratır, açık lisans sözünü zayıflatır. Reddedildi.
- **Çekirdeğe `Gc<T>` eklemek:** GC'sizlik iddiasını çürütür ve tür sistemini ikiye böler; ADR 0002'de reddedildi.
