# Mimari Karar Kayıtları (ADR)

Bu klasör, Cantle projesinin **mimari karar kayıtlarını** (Architecture Decision Record, ADR) barındırır. Her ADR, projenin yönünü etkileyen tek bir kararı; kararın bağlamını, gerekçesini, sonuçlarını ve değerlendirilen alternatifleri kısa ve kalıcı biçimde kaydeder. ADR'ler "neden böyle yaptık?" sorusunun arşividir; kod ve RFC'ler "ne ve nasıl" sorusunu yanıtlar.

## ADR mi, RFC mi?

- **RFC (`rfcs/`)** dilin kendisine dair tasarım önerileridir: sözdizimi, tür sistemi, bellek modeli, hata yönetimi, efektler, köprüler. Taslak → tartışma → FCP (10 gün son yorum dönemi) → kabul/red → uygulandı sürecinden geçer; topluluk yorumuna açıktır.
- **ADR (`decisions/`)** proje ve mimari kararlarıdır: derleyicinin hangi dille yazılacağı, lisans, depo yapısı, ad, ilk kilometre taşının kapsamı. Kısa (1–2 sayfa), tek bir karara odaklıdır ve değiştirilmez; yalnızca yeni bir ADR ile geçersiz kılınır.

Bir RFC kabul edildiğinde dilin tasarımını değiştirir; ADR ise bu tasarımı hayata geçiren proje kararlarını (araç, süreç, kapsam, kimlik) kayda geçirir. İkisi birbirine atıf yapar ama birbirinin yerine geçmez.

## Biçim

Dosya adı `NNNN-kisa-ad.md` biçimindedir (ör. `0001-derleyici-dili-rust.md`); numara sıfırdan başlar, dört hanelidir ve hiçbir zaman yeniden kullanılmaz. Her ADR şu başlıkları içerir:

```md
# ADR NNNN: Başlık

- **Durum:** Öneri | Kabul edildi | Değiştirildi | Geçersiz
- **Tarih:** GG Ay YYYY
- **İlgili:** varsa RFC/ADR/plan bölümü

## Bağlam
Kararın verildiği durum, kısıtlar ve sorun.

## Karar
"X yapılacaktır" biçiminde net, ölçülebilir ifadeler.

## Sonuçlar
Kararın olumlu ve olumsuz sonuçları, bedeller, izleme ölçütleri.

## Alternatifler
Değerlendirilen ve reddedilen seçenekler, neden reddedildikleri.
```

### Durum değerleri

| Durum | Anlamı |
|---|---|
| **Öneri** | Tartışmaya açık; henüz yürürlükte değil. |
| **Kabul edildi** | Yürürlükte. Koşullu kabulde koşul, durum satırında ya da kararda belirtilir. |
| **Değiştirildi** | Yerine yeni bir ADR geçti; eski kayıt silinmez, üstü çizilmez, yalnızca durum güncellenir ve yeni ADR numarası belirtilir. |
| **Geçersiz** | Artık uygulanmıyor ve yerine geçen bir karar yok. |

Kabul edilmiş bir ADR'nin metni sonradan değiştirilmez; düzeltme gerekiyorsa yeni bir ADR yazılır ve eskisi "Değiştirildi" olarak işaretlenir.

## Dizin

| No | Başlık | Durum | Tarih |
|---|---|---|---|
| [0001](0001-derleyici-dili-rust.md) | Derleyicinin Rust ile Yazılması | Kabul edildi | 27 Aralık 2026 |
| [0002](0002-gcsiz-bellek-modeli.md) | Çöp Toplayıcı Olmaması | Kabul edildi (kesinleşti) | 27 Aralık 2026 |
| [0003](0003-cift-lisans.md) | Çift Lisans (MIT OR Apache-2.0) | Kabul edildi | 27 Aralık 2026 |
| [0004](0004-monorepo-ve-depo-yapisi.md) | Monorepo ve Depo Yapısı | Kabul edildi | 27 Aralık 2026 |
| [0005](0005-ad-ve-kurumsal-kimlik.md) | Ad ve Kurumsal Kimlik: "Cantle" | Kabul edildi (marka araştırması koşuluyla) | 27 Aralık 2026 |
| [0006](0006-ilk-kilometre-tasi-0-1.md) | İlk Kilometre Taşı — Cantle 0.1 "Kıvılcım" | Kabul edildi | 27 Aralık 2026 |
| [0007](0007-acik-sorular-ve-kararlar.md) | Açık Sorular ve Kararlar — Planın 25. Bölümünün Kapatılması | Kabul edildi | 27 Aralık 2026 |

## İlgili belgeler

- Proje Planı: [`docs/plan/Cantle-Proje-Plani.md`](../docs/plan/Cantle-Proje-Plani.md) — bu ADR'lerin dayandığı kaynak.
- RFC'ler: [`rfcs/`](../rfcs/) — dil tasarımı önerileri (0001–0007).
- Yönetişim ve süreç: `GOVERNANCE.md`, `CONTRIBUTING.md`.
