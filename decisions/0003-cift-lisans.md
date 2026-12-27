# ADR 0003: Çift Lisans (MIT OR Apache-2.0)

- **Durum:** Kabul edildi
- **Tarih:** 27 Aralık 2026
- **İlgili:** Proje Planı Bölüm 21.2, 25 (karar 5); `LICENSE-MIT`, `LICENSE-APACHE`, `TRADEMARK.md`

## Bağlam

Cantle'nin lisansı üç şeyi aynı anda yapmalıdır: sistem programlama topluluğunun alıştığı ve katkı vermekten çekinmeyeceği bir lisans olmalı; şirketlerin üretimde kullanmasını ve derleyiciye gömülmesini engellememeli; C/C++/Rust/BSD ekosisteminden gelen kütüphanelerle köprü kurmayı hukuken zorlaştırmamalı. Ayrıca proje ileride tek taraflı olarak lisans değiştirmemeli — bu, katkıcıya güven verir.

## Karar

1. **Çift lisans: `MIT OR Apache-2.0`.** Kullanıcı iki lisanstan birini seçer. Kapsam: derleyici, çalışma zamanı, standart kütüphane, araçlar (`cantleup`, LSP, biçimlendirici), Cantle UI ve resmi köprüler. Depodaki dosyalar `LICENSE-MIT` ve `LICENSE-APACHE` altında dağıtılır; her kaynak dosyanın başında lisans başlığı aranmaz, kök `LICENSE-*` ve `README` yeterlidir.
2. **Dokümantasyon: `CC BY 4.0`.** `docs/` altındaki kitap, dil başvurusu ve eğitimler; kod örnekleri `MIT OR Apache-2.0` kalır.
3. **CLA yok; DCO var.** Katkıcı telif hakkını korur. Her commit `Signed-off-by` satırı taşır (`git commit -s`); CI'da DCO denetimi zorunludur. Proje, katkıları ayrı bir lisansla yeniden lisanslayamaz.
4. **Marka ayrı kalır.** Ad ve logo `TRADEMARK.md` ile yönetilir; lisans, marka kullanım hakkı vermez (fork'lar adı/logo'yu farklı biçimde kullanır).
5. **Bağımlılık uyumluluğu:** Çalışma zamanı ve derleyici yalnızca MIT, Apache-2.0, BSD, ISC, Zlib veya LLVM istisnalı lisanslı üçüncü parti kod içerir. GPL/AGPL bağımlılıklar reddedilir; `cargo-deny` CI'da lisans listesini denetler.

## Sonuçlar

**Olumlu:**

- Rust ekosisteminin standardıdır; Rust ile yazılmış derleyiciye katkı verenler ve `cargo` bağımlılıkları için tanıdıktır.
- Apache-2.0'ın patent lisansı, kullanıcı ve katkıcıları patent davalarına karşı korur; MIT ise en basit kullanımı isteyenlere kolaylık sağlar.
- MIT lisanslı C/C++/Rust/BSD kütüphaneleriyle köprü (Cantle Bridge) ve statik bağlama sorunsuzdur.
- CLA olmaması katkıcı için güven verir: proje "bir gün kapalı lisanslı sürüme geçer" tehdidini yapısal olarak taşıyamaz.
- DCO, katkı sahipliğini kaydetmenin hafif yoludur; imza süreci katkıyı yavaşlatmaz.

**Olumsuz ve bedeller:**

- **Yeniden lisanslama pratikte imkânsızdır:** tüm katkıcıların onayı gerekir. Bu bilinçli bir bedeldir; lisans istikrarı ve güven kazandırır.
- Apache-2.0'ın patent ve değişiklik bildirimi hükümleri MIT'ten daha ayrıntılıdır; bazı kullanıcılar MIT'i seçer, bazı şirket hukuk birimleri ise Apache-2.0'ı tercih eder — iki dosyayı da okumak zorunda kalırlar.
- DCO denetimi CI'da ek bir adımdır; `Signed-off-by` unutan katkıcıların PR'ları kırmızı yanar (yeniden yazma gerektirir).
- `CC BY 4.0` dokümantasyon lisansı, kod lisansından farklıdır; kullanıcıların bunu ayırt etmesi gerekir.
- Hukuki danışmanlık değildir; ticari kullanım öncesi marka ve lisans konularında avukat görüşü alınmalıdır (bkz. ADR 0005).

## Alternatifler

- **Yalnızca MIT:** En basit ve en izin verici; ama patent lisansı içermez ve şirketlerin hukuk birimleri için Apache-2.0 kadar güvenilir değildir. Çift lisans bu iki seçeneği birlikte sunar. Reddedildi.
- **Yalnızca Apache-2.0:** Patent koruması iyi; ama MIT'in basitliğini ve C ekosistemiyle alışkanlığını kaybeder. Reddedildi.
- **MPL-2.0:** Dosya düzeyinde copyleft; katkıyı ve şirket içi fork'ları kısıtlar, hukuk birimlerinde ek inceleme gerektirir. Reddedildi.
- **GPL/AGPL:** Ticari kullanımı ve köprü ekosistemini caydırır; derleyiciye gömülmeyi engeller. Reddedildi.
- **Çift lisans + CLA (şirket sahipliği):** Projenin yeniden lisanslama esnekliği sağlar; ama katkıcıyı telif hakkından vazgeçmeye zorlar ve güveni azaltır. Reddedildi.
- **Lisans + istisna (LLVM tarzı):** Gereksiz karmaşıklık; çift lisans zaten yeterli esnekliği verir. Reddedildi.
