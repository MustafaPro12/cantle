# Cantle'a Katkı

Cantle şu anda tasarım ve planlama aşamasında. Bu aşamada en değerli katkı; dil tasarımına dair fikirler, eleştiriler, RFC taslakları ve dokümantasyon düzeltmeleridir.

## Katkı vermeden önce

1. [Cantle Proje Planı](docs/plan/Cantle-Proje-Plani.md) belgesini okuyun. Dilin ilkeleri (GC'sizlik, güvenli varsayılan, maliyetin görünürlüğü) bu belgede tanımlıdır.
2. Büyük bir değişiklik önermeden önce bir issue açın ya da Discussions'ta tartışın.
3. Dil değişiklikleri (sözdizimi, tür sistemi, bellek modeli, standart kütüphane API'si) RFC sürecinden geçer: `rfcs/0000-template.md` şablonunu kopyalayıp `rfcs/` altına taslak olarak ekleyin.

## Commit biçimi

- [Conventional Commits](https://www.conventionalcommits.org/) kullanın: `feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`.
- Her commit **DCO** (Developer Certificate of Origin) imzası taşımalıdır: `git commit -s` ile `Signed-off-by: Ad Soyad <eposta>` satırı eklenir. CLA yoktur; katkılarınızın telif hakkı sizde kalır.

## Dil

- Dokümantasyon Türkçe ve İngilizce olarak tutulur. Türkçe kaynak dil, İngilizce çeviriler `en/` altında yer alır.
- Kod tanımlayıcıları ve standart kütüphane API'leri İngilizce yazılır.

## Hata bildirimi

Bir hata bildirirken lütfen şunları ekleyin:

- Cantle sürümü (`cantle --version`)
- İşletim sistemi ve hedef mimari
- En küçük yeniden üretim örneği (`.cnt` dosyası)
- Beklenen ve gerçek davranış

## Davranış

Bu proje [Davranış Kuralları](CODE_OF_CONDUCT.md) belgesine tabidir. Katılım, bu kurallara uymayı kabul etmek demektir.
