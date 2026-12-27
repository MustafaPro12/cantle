<div align="center">

# Cantle

**Çöp toplayıcısı olmayan, yapay zeka, web, arayüz, oyun ve yerel uygulama için tek dil.**

Cantle Programming Language · Tasarım aşamasında (0.1 öncesi)

</div>

---

Cantle; Rust'ın GC'siz bellek güvenliğini ve ham hızını, C++'ın donanıma yakın performansını, Python'ın okunabilirliğini ve JavaScript'in web'deki kolaylığını tek bir dilde birleştirmeyi hedefleyen yeni bir programlama dilidir. Yanında sıfırdan yazılacak **Cantle UI** arayüz araç seti, gömülü tensörler ve otomatik türev gibi yapay zeka desteği ve diğer dillerin kütüphanelerini tek bir paket deneyimiyle kullanmayı sağlayan **Cantle Bridge** gelir.

> **Durum:** Tasarım belgeleri tamamlandı ve ilk derleyici iskeleti çalışıyor: `cantle` komut satırı aracı Cantle kaynak kodunu sözlük çözümleyip ayrıştırabiliyor (`cantle check dosya.cnt`). Anlam çözümleme, tür ve ödünç denetimi ile kod üretimi henüz yoktur; ilk hedef aşağıdaki yol haritasındaki **0.1 "Kıvılcım"** sürümüdür.

## Neden Cantle?

- **GC yoktur.** Duraklama, GC iş parçacığı, yığın taraması, yazma bariyeri yoktur. Bellek değer semantiği, sahiplik ve deterministik yıkımla yönetilir.
- **Ömür (lifetime) yazmadan güvenlik.** `let` / `inout` / `sink` parametre modları ve derleyicinin çıkardığı ömürler günlük kodun çoğunu ömür yazmadan güvenli kılar.
- **Yapay zeka için birinci sınıf.** Tensörler, biçim (shape) kontrolü, `grad` efektiyle otomatik türev, GPU çekirdekleri, SIMD ve önbellek dostu veri düzeni.
- **Tek dille her yüzey.** Web sayfası, Windows/macOS/Linux yerel uygulaması, 2D/3D oyun, terminal aracı ve Cantle UI ile arayüz.
- **Diğer dillerin kütüphaneleri.** `cantle add` ile C/C++, Python, JavaScript/TypeScript, Rust, JVM, .NET ve WASM kaynaklı paketler tek bir tipli API arkasında kullanılır.
- **Araçlar dille doğar.** `cantle new`, `build`, `run`, `test`, `bench`, `fmt`, `lsp`, `dbg`, `publish` ilk günden standarttır.

## Cantle 60 saniyede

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

Parametre modları: kopya yok, sürpriz yok.

```cnt
struct Tampon { veri: List<u8> }

fn uzunluk(b: Tampon) -> Int { b.veri.len() }            // ödünç: kopya yok
fn ekle(inout b: Tampon, bayt: u8) { b.veri.push(bayt) } // değiştirir
fn tuket(sink b: Tampon) -> List<u8> { b.veri }          // sahipliği alır

fn main() {
    var b = Tampon(veri: [])
    ekle(&b, 1)
    let n = uzunluk(b)
    let veri = tuket(b)        // b artık kullanılamaz
    print("{n} bayt, {veri.len()} öğe")
}
```

## Yol haritası

| Sürüm | Hedef | Durum |
|---|---|---|
| 0.1 "Kıvılcım" | Dil çekirdeği, GC'siz bellek modeli, LLVM, C FFI, `cantle` CLI, dar standart kütüphane, ilk LSP | Devam ediyor — sözlük çözümleyici ve ayrıştırıcı hazır |
| 0.2–0.3 | `region`, dinamik arayüzler, wasm, paket yöneticisi ve kayıt defteri alfa, tam LSP, hata ayıklayıcı, REPL, C++ köprüsü, async/aktörler | Planlandı |
| 0.4 | Tensörler, `grad`, `cantle-ml`, GPU, Python köprüsü, WASM Component | Planlandı |
| 0.5 | **Cantle UI** masaüstü sürümü | Planlandı |
| 0.6 | Oyun motoru desteği, Cantle UI web | Planlandı |
| 0.7–1.0 | Mobil, JVM/.NET köprüleri, kararlılık, 1.0 | Planlandı |

Tam plan için: [Cantle Proje Planı](docs/plan/Cantle-Proje-Plani.md)

## Katkı

Proje tasarım aşamasında olduğu için şu an en değerli katkı fikir, eleştiri ve dil tasarımı tartışmalarıdır. Katkı kuralları, lisans ve yönetişim için [CONTRIBUTING.md](CONTRIBUTING.md) ve [GOVERNANCE.md](GOVERNANCE.md) dosyalarına bakabilirsin.

## Lisans

Kod, `MIT OR Apache-2.0` çift lisansı altındadır. Ayrıntılar için [LICENSE-MIT](LICENSE-MIT) ve [LICENSE-APACHE](LICENSE-APACHE) dosyalarına bakın. Dokümanlar `CC BY 4.0` lisanslıdır. Marka kullanımı [TRADEMARK.md](TRADEMARK.md) ile düzenlenir.

## Derleyici (ilk iskelet)

`compiler/` altında Rust ile yazılmış dört sandıklı bir çalışma alanı var: `cantle-diag` (tanılar), `cantle-lexer` (sözlük çözümleyici), `cantle-parser` (ayrıştırıcı) ve `cantle-cli` (`cantle` komutu).

```sh
cd compiler
cargo build --release
./target/release/cantle check ../examples/tur.cnt
./target/release/cantle parse --json ../examples/merhaba.cnt
```

Durum: 86 test geçiyor, dil referansındaki 106 kod bloğunun tamamı tanısız ayrıştırılıyor, 3.120 değiştirilmiş girdiyle fuzz testinde panik yok. Anlam çözümleme, tür denetimi, ödünç denetimi ve kod üretimi henüz yok; ayrıntılar için [compiler/README.md](compiler/README.md) ve [compiler/CONFORMANCE.md](compiler/CONFORMANCE.md).

## Dokümantasyon

- [Cantle Proje Planı](docs/plan/Cantle-Proje-Plani.md) — vizyon, tasarım, mimari, yol haritası ve riskler
- [Cantle Dil Referansı (taslak)](docs/reference/Cantle-Dil-Referansi.md) — sözlüksel yapı, EBNF dilbilgisi, tür sistemi, bellek modeli ve tüm dil kuralları
- [EBNF dilbilgisi](docs/reference/grammar.ebnf) — makine okunabilir dilbilgisi
- [Açık soruların kararları](docs/reference/Acik-Sorular-Kararlari.md) — S-01…S-42 sorularının kapatılması
- [RFC'ler](rfcs/) — dil değişiklik önerileri ([şablon](rfcs/0000-template.md)); 0001–0007 kabul edildi
- [Mimari Karar Kayıtları](decisions/README.md) — alınan kararlar ve gerekçeleri (0001–0007)

## Katkı
