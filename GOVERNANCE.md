# Cantle Yönetişimi

## 0.x dönemi

Cantle, 0.x sürümleri boyunca proje sahibi (**BDFL**) ve bakımcılar ekibi tarafından yönetilir. Kararlar herkese açık biçimde kayıt altına alınır:

- Mimari kararlar `decisions/` klasöründeki ADR (Architecture Decision Record) dosyalarında tutulur.
- Dil değişiklikleri `rfcs/` klasöründeki RFC'lerde tartışılır ve karara bağlanır.

## Katkı merdiveni

1. **Katkıcı:** Issue, RFC ya da pull request ile katkıda bulunan herkes.
2. **Gözden geçiren (reviewer):** Düzenli ve kaliteli katkı sunmuş, belirli bir alanda inceleme yapabilen kişi.
3. **Bakımcı (maintainer):** Bir alanın (ör. derleyici ön yüz, standart kütüphane, araçlar, dokümantasyon) sahibi; birleştirme yetkisi vardır.

## RFC süreci

1. Taslak: `rfcs/0000-template.md` şablonu kopyalanır, `rfcs/` altına numarayla eklenir.
2. Tartışma: En az 10 günlük son yorum dönemi (Final Comment Period) açılır.
3. Karar: Kabul, red ya da ertelenir. Konsensüs yoksa bakımcıların 2/3 çoğunluğuyla oylama yapılır.
4. Uygulama: Kabul edilen RFC dilin referansına ve sürüm notlarına işlenir.

Küçük değişiklikler (yazım hataları, dokümantasyon, küçük iyileştirmeler) için issue yeterlidir.

## Sürüm politikası

- Sürümleme [Semantic Versioning](https://semver.org/)'e göre yapılır.
- 0.x döneminde kırıcı değişiklikler mümkündür; her biri sürüm notlarında ve değişim kaydında belgelenir.
- Dilin dilbilgisi değişiklikleri "edition" mekanizmasıyla yönetilir; eski kod derlenmeye devam eder.
- 1.0'dan sonra kırıcı değişiklik yapılmaz.

## 1.0 sonrası

Projenin bağımsız bir vakıf ya da şemsiye kuruluş altında yönetilmesi hedeflenir. Lisans değişmez. Yönetişim bu dosyada yazılıdır.

## Uyuşmazlıklar

Davranış Kuralları ihlalleri [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) belgesindeki süreçle ele alınır. Güvenlik açıkları için [SECURITY.md](SECURITY.md) belgesine bakın.
