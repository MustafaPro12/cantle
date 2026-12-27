# ADR 0005: Ad ve Kurumsal Kimlik: "Cantle"

- **Durum:** Kabul edildi (0.1 herkese açılmadan önceki marka araştırması koşuluyla)
- **Tarih:** 27 Aralık 2026
- **İlgili:** Proje Planı Bölüm 23, 25 (karar 6); ADR 0003, `TRADEMARK.md`

## Bağlam

Dilin adı hem teknik hem hukuki bir seçimdir: kısa, okunuşu kolay, dosya uzantısına uygun ve kullanılmamış olmalıdır. Aralık 2026'da yapılan kontrolde "Cantle" adında bir programlama dili bulunamadı. "Cantle" İngilizcede eyerin arka parçası anlamına gelir ve soyadı olarak da kullanılır.

Ancak aynı adda bir yazılım şirketi vardır: **Cantle Technology Corporation** (Parrish, Florida). API, AWS, SAP, web geliştirme ve danışmanlık yapan küçük bir hizmet şirketidir. Farklı bir iştir (hizmet şirketi, dil ürünü değil), ama ikisi de "yazılım" alanındadır; marka karışıklığı riski sıfır değildir.

## Karar

1. **Dilin adı "Cantle" olarak kalır.** Tanıtımda ve ilk kullanımlarda açıklayıcı "Cantle Programming Language" (Türkçede "Cantle programlama dili") ifadesi kullanılır; ad tek başına bir yazılım ürünü gibi konumlandırılmaz.
2. **Kimlik ayırt edici seçilir:** GitHub organizasyonu `cantle-lang` (yalnız `cantle` değil), alan adı `cantle.dev` (müsait değilse `cantle-lang.org`, o da alınmışsa `cantle-language.org`), kayıt defteri `pkg.cantle.dev`, dokümanlar `docs.cantle.dev`, oyun alanı `play.cantle.dev`. Logo, Cantle Technology Corporation'ın görsel kimliğine benzemeyen özgün bir tasarım olur.
3. **Adlar erken rezerve edilir:** `crates.io`, PyPI, npm, Docker Hub, YouTube, X/Twitter, Bluesky ve Mastodon'da `cantle` / `cantle-lang` adları 0.1'den önce alınır. Dosya uzantısı `.cnt`, MIME türü `text/x-cantle` olur; GitHub Linguist'e dil kaydı 0.2'de yapılır.
4. **0.1 herkese açılmadan önce marka araştırması yapılır:** USPTO, EUIPO ve TÜRKPATENT'te "Cantle" için 9. sınıf (yazılım) ve 42. sınıf (yazılım hizmetleri) araştırılır. Çakışma çıkarsa seçenekler sırasıyla: birlikte var olma (hobi ölçeğinde düşük risk), ayırt edici ek ("Cantle Language"), ya da **yeniden adlandırma**. Yeniden adlandırmanın en ucuz zamanı 0.1'den öncesidir.
5. **Marka, lisanstan ayrıdır.** Kod `MIT OR Apache-2.0` ile dağıtılır (ADR 0003); "Cantle" adı ve logosu `TRADEMARK.md` ile korunur. Uyumlu kullanım (dilin adını anmak, "Cantle ile yazılmıştır" demek) serbesttir; ürün adı olarak kullanmak izne tabidir. Yönetişim 0.x'te proje sahibi (BDFL) + bakımcılardadır; 1.0 sonrası bağımsız bir vakıf öngörülür.

## Sonuçlar

**Olumlu:**

- Ad kısa, telaffuzu kolay ve teknik çağrışımları temizdir; `.cnt` uzantısı ve `cnt` kod bloğu etiketi doğal uyum sağlar.
- `cantle-lang` organizasyonu ve açıklayıcı "Cantle Programming Language" ifadesi, aynı adlı hizmet şirketinden ayırt etmeyi kolaylaştırır.
- Marka araştırması ve rezervasyon 0.1 öncesine konduğu için olası bir çakışmanın maliyeti en düşük anda karşılanır.
- Markanın lisanstan ayrı yönetilmesi, kodun özgürce fork'lanmasına izin verirken adın karışıklığa yol açmasını önler.

**Olumsuz ve bedeller:**

- **Marka riski sıfırlanmadı:** Cantle Technology Corporation ile aynı "yazılım" alanında olmak, arama sonuçlarında karışıklık ve olası bir itiraz riski taşır. Bu, hobi ölçeğinde kabul edilebilir; ticari kullanımda hukuki görüş gerekir.
- Marka araştırması ve tescil (USPTO, EUIPO, TÜRKPATENT) maliyet ve zaman ister; 0.1'i geciktirebilir.
- Alan adı `cantle.dev` alınmışsa `cantle-lang.org` veya `cantle-language.org` gibi daha uzun bir ada geçilir; bu, tanıtım tutarlılığını bir miktar zayıflatır.
- Adların erken rezerve edilmesi (crates.io, PyPI, npm, sosyal hesaplar) hesap güvenliği ve devamlılık sorumluluğu doğurur.
- Bu ADR bir hukuki görüş değildir; ticari kullanıma geçmeden önce bir marka vekiline danışılması önerilir.

## Alternatifler

- **Adı şimdi değiştirmek (ör. "Kavram", "Töz", "Yapı" gibi özgün bir ad):** Çakışma riskini büyük ölçüde azaltır; ancak "Cantle" halihazırda proje planında, depoda ve ilk RFC'lerde yerleşiktir ve uluslararası kullanıma daha uygundur. Risk yönetimi (ayırt edici kimlik + araştırma) seçildi. Şimdilik reddedildi; araştırma çakışma gösterirse yeniden adlandırma açıktır.
- **"Cantle" adını hiç kullanmayıp tamamen açıklayıcı bir ad ("Cantle Language") kullanmak:** Karışıklığı azaltır; ama marka olarak korunması zor bir ifade olur ve kullanımda hantal kalır. Tanıtımda açıklayıcı ekin kullanılması yeterli görüldü. Reddedildi.
- **Marka tescili için 0.1'i bekletmek:** Güvenli; ama ilk sürümü aylarca geciktirir. Araştırma 0.1 öncesine, tescil ise 0.1 sonrasına kondu. Reddedildi.
- **Alan adı olarak yalnızca `cantle.dev`'e bağlanmak:** Kısa ve akılda kalıcı; ama müsait olmama ve tek noktaya bağlılık riski var. Yedek alan adlarıyla birlikte seçildi. Reddedildi.
- **Markayı tümüyle lisansla birlikte serbest bırakmak:** Basit; ama dilin adı üzerinde kalite denetimi ve karışıklık önleme imkânı kalmaz. Reddedildi.
