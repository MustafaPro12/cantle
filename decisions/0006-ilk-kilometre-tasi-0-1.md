# ADR 0006: İlk Kilometre Taşı — Cantle 0.1 "Kıvılcım"

- **Durum:** Kabul edildi
- **Tarih:** 27 Aralık 2026
- **İlgili:** Proje Planı Bölüm 1, 19, 24, 25 (karar 6); RFC 0001–0007

## Bağlam

Cantle'nin vizyonu geniş: GC'siz bellek modeli, etki sistemi, async/aktörler, makrolar, bölgeler, kendi arayüz araç seti, oyun motoru, yapay zeka paketi, paket kayıt defteri ve 1.0'da kararlılık. Bu vizyonun tamamı ilk sürüme sıkıştırılırsa proje yıllarca "hiçbir şey çalışmayan" bir tasarım olarak kalır. Öte yandan çok küçük bir ilk sürüm de dilin temel iddiasını (GC'siz bellek, güvenli C köprüsü) kanıtlamaz.

0.1'in işi, dilin çekirdeğini üç işletim sisteminde çalışan, kullanılabilir bir araç zinciriyle yayınlamak ve tasarımın en riskli varsayımlarını gerçek programlarla sınamaktır. Kapsam, "yeni özellik eklenmez" kuralıyla sabitlenir; zaman aşılırsa kapsam kesilir, takvim uzatılmaz.

## Karar

1. **0.1 "Kıvılcım"ın kapsamı aşağıdaki listeyle sınırlıdır:**
   - **Sözdizimi:** `fn`, `let`/`var`, `struct`, `enum`, kapsayıcı ve guard'lı `match`, `if`/`while`/`for`, aralıklar, kapanışlar, metin enterpolasyonu, modüller, `use`, `pub`, öznitelikler (`@derive`, `@noalloc`, `@deprecated`), `test`/`bench`/`expect`.
   - **Tipler:** ilkeller, `String`, `List`, `Map`, `Set`, `Option`, `Result`, demetler, `Array<T, N>`, fonksiyon tipleri; monomorfize generikler, statik dağıtımlı arayüzler, temel const generics; `?` ve `@must_use`.
   - **Bellek:** değer semantiği + CoW; `let`/`inout`/`sink`; çıkarılan ömürler; `Box<T>`, `Shared<T>`/`Weak<T>`; `Drop`; `@noalloc` doğrulaması; `unsafe` blokları ve ham işaretçiler.
   - **Arka uç ve çalışma zamanı:** LLVM; x86_64 Windows, x86_64/aarch64 macOS, x86_64 Linux (glibc + musl); debug bilgisi ve `--release`; ayırıcı, panik + geri izleme, başlangıç; tek iş parçacıklı.
   - **C FFI:** `extern "c"`, `cantle bind c --header`, sistem kütüphanesi bağlama, `Drop` sarmalayıcıları.
   - **Araçlar:** `cantle new`, `init`, `add` (yol/git bağımlılığı), `build`, `run`, `test`, `bench`, `fmt`, `lint`, `clean`, `--target`, `--json` tanılar, kabuk tamamlama; `cantleup`; LSP'de tanılar, hover, tanıma git, temel tamamlama ve biçimlendirme.
   - **Standart kütüphane:** `core` + `alloc` + `std`-min: `io`, `fs` temelleri, `env`/`args`, `path`, `math`, `time`, `collections`, iteratörler, metin biçimlendirme/ayrıştırma, `rand` (PCG), `json` (0.1.x'te).
   - **Doküman ve kalite:** Cantle Kitabı (EN + TR), dil referansı, 25 örnek, hata indeksi, sürüm notları; 150+ uyumluluk testi, 6 benchmark, 50+ tanı testi, üç işletim sisteminde CI, parser fuzz smoke ve 24 saatlik fuzz'ta 0 panik.
2. **0.1'e bilinçli olarak girmez:** async/aktörler/efektler, makrolar, `region` (0.2), `any` dinamik arayüzler (0.2), wasm (0.2), paket kayıt defteri (0.1'de yalnızca yol/git bağımlılığı), hata ayıklayıcı entegrasyonu, Python/JS köprüleri, GPU/AI, UI, oyun, self-hosting, kararlılık vaadi ve `no_std`/gömülü.
3. **Çıkış kriterleri:** 150+ uyumluluk testi; 6 benchmark; n-body'nin Rust'ın %20'si içinde olması; `0.1.0` sürümü; 24 saatlik fuzz'ta 0 panik. Vitrin demoları: `cantle new merhaba && cantle run`, CLI şablonu, `cantle bind c --header sqlite3.h` ile SQLite, benchmark'lar, "aynı iş, üç bellek" ve `cantle run --stats`.
4. **Süre ve efor:** Faz 0 (temel) ekip 2 ay / solo 3 ay; Faz 1 (Kıvılcım) ekip 5–6 ay / solo 8–11 ay; efor 14–18 kişi-ay. Solo tam zamanlı 0.1 yaklaşık 9–11 ay, yarı zamanlı yaklaşık 2 yıl sürer.
5. **Durdurma kriteri:** 0.1, solo tam zamanlı 15 ayda (ekip 9 ayda) çıkmazsa kapsam şu sırayla kesilir: önce const generics, sonra `@derive`, sonra `Map` standart kütüphaneden çıkar. Listeye yeni özellik eklenmez; kapsam değişikliği yeni bir ADR ister.

## Sonuçlar

**Olumlu:**

- Hedef tek ve ölçülebilirdir: üç işletim sisteminde çalışan, C kütüphanelerini kullanabilen, bellek modelini kanıtlayan bir dil.
- "Yeni özellik eklenmez" kuralı kapsam kaymasını engeller; zaman aşımında takvim değil kapsam esner.
- Riskli varsayımlar (GC'siz bellek ergonomisi, C köprüsü, LLVM kod üretimi, derleyici hızı) 0.1'de gerçek programlarla sınanır.
- Net çıkış kriterleri "ne zaman bitti?" sorusunu öznel olmaktan çıkarır.

**Olumsuz ve bedeller:**

- 0.1'de async, efektler, makrolar, paket kayıt defteri ve Python köprüsü yoktur; "Cantle ile ciddi bir şey yazılamaz" eleştirisi 0.2–0.4'e kadar sürecektir.
- Solo geliştirici için 8–11 aylık takvim iyimserdir; 15 ayı aşarsa kapsam kesintileri dilin çekiciliğini azaltabilir (const generics ve `@derive` kullanıcı deneyimini doğrudan etkiler).
- 150+ uyumluluk testi, 24 saatlik fuzz ve üç işletim sisteminde CI, erken aşamada önemli bir mühendislik yatırımıdır.
- Standart kütüphanenin dar tutulması (`json` 0.1.x'e ertelenir) ilk kullanıcıları küçük araçlar yazmaya zorlar.
- Erken sürüm olduğu için kararlılık vaadi yoktur; 0.1'i üretimde kullananlar kırıcı değişikliklere hazır olmalıdır.

## Alternatifler

- **Daha büyük bir ilk sürüm (async, paket kayıt defteri, Python köprüsü ile):** Vizyonu daha erken gösterir; ama takvimi en az iki katına çıkarır ve riskli varsayımların sınanmasını geciktirir. Reddedildi.
- **Daha küçük bir ilk sürüm (yalnızca "merhaba dünya" derleyicisi):** Hızlı çıkar; ama GC'siz bellek modelini ve C köprüsünü kanıtlamadığı için tasarımın en riskli kısmı ertelenir. Reddedildi.
- **Takvimi sabit tutup kapsamı esnetmemek:** 15 ayda bitmezse proje tıkanır; kapsam kesme sırası (const generics → `@derive` → `Map`) önceden belirlenerek bu risk azaltıldı. Reddedildi.
- **0.1'i yayınlamadan önce tüm tasarımı (RFC'ler, 0.2+ özellikleri) tamamlamak:** Analiz felcine yol açar; RFC'ler yazıldı ama uygulama geri bildirimle olgunlaşmalıdır. Reddedildi.
- **Sürüm numarasını 0.1 yerine 0.0.1 yapmak:** Daha dürüst bir "erken" işareti olur; ama 0.1 zaten kararlılık vaadi taşımaz ve 0.1 etiketi 0.2, 0.3 gibi sıralı yol haritasıyla uyumludur. Reddedildi.
