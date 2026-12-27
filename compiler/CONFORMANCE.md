# Cantle 0.1 — uyum (conformance) raporu

Bu belge, 0.1 derleyici iskeletinin (`cantle-lexer` + `cantle-parser`) dil referansındaki
örneklerle ne kadar uyumlu olduğunu ve bilinçli sapmaları kayda geçirir.

## Özet

| Ölçüt | Değer |
|---|---|
| Kaynak | [`docs/reference/Cantle-Dil-Referansi.md`](../docs/reference/Cantle-Dil-Referansi.md) |
| Çıkarılan ```` ```cnt ```` bloğu | **106** |
| Olduğu gibi tam program olarak ayrıştırılan | **86** |
| `fn __parca() { ... }` gövdesine sarılarak ayrıştırılan | **20** |
| Dışlanan blok | **0** |
| Tanı üreten blok | **0** |
| Sonuç | **106 / 106 tanısız** |

Uyum testi: [`crates/cantle-parser/tests/conformance.rs`](crates/cantle-parser/tests/conformance.rs).

```sh
cargo test -p cantle-parser --test conformance -- --nocapture
# uyum: 106/106 blok tanısız (86 tam program, 20 deyim/ifade parçası)
```

Ayrıca `examples/merhaba.cnt` ve `examples/tur.cnt` (README'deki "Cantle 60 saniyede"
örneklerinin birebir kopyası) tanısız ayrıştırılır; bu da aynı test dosyasında denetlenir.

## Yöntem

1. Referans belge satır satır taranır; satır başı ```` ```cnt ```` olan çitlerden bir
   sonraki çite kadar olan gövde bir blok olarak alınır. Belgedeki diğer çitler
   (`ebnf`, düz ```` ``` ````, kabuk örnekleri) alınmaz.
2. Her blok `parse()` ile **tam program** olarak ayrıştırılır. Tanı çıkmazsa blok sayılır.
3. Tanı çıkarsa blok bir fonksiyon gövdesine sarılıp yeniden denenir:

   ```
   fn __parca() {
   <blok>
   }
   ```
4. Sarılı hâli de tanı üretirse blok başarısız sayılır; test hangi blokta olduğunu,
   bloğun kendisini ve iki denemenin tanılarını yazdırıp düşer.
5. Test; blok sayısını (106), tam program sayısını (86) ve parça sayısını (20) sabitler.
   Referans belgeye blok eklenir ya da ayrıştırıcı bir parçayı üst düzeyde kabul etmeye
   başlarsa test bunu açıkça bildirir ve bu belge güncellenir.

**Dışlanan blok yoktur.** Belgede geçersiz örnekler ayrı bir işaretle değil, blok içinde
`// HATA: ...` yorumlarıyla gösterilir; bu satırlar yorum olduğu için ayrıştırmayı
etkilemez ve blokların tamamı geçerli kabul edilebilir. Bu yüzden 106 bloğun hepsi
teste girer; hiçbiri elenmemiştir.

## Parça olarak ayrıştırılan 20 blok

Bu bloklar dil referansında **deyim** ya da **ifade** anlatmak için yazılmıştır; üst düzeyde
öğe (fonksiyon, yapı, ...) içermezler. Bu yüzden tam program olarak değil, bir fonksiyon
gövdesine sarılarak ayrıştırılırlar. Numaralar belgedeki ```` ```cnt ```` bloklarının
sırasıdır (1'den başlar); "satır", bloğun ilk kod satırının belgedeki satır numarasıdır.

| # | Satır | İçerik (ilk satır) | Neden parça |
|---:|---:|---|---|
| 003 | 362 | `let c_kodu = r#"printf("%d\n", x);"#` | Ham dizgi değişmezleri; üst düzey deyim |
| 005 | 440 | `let cizim = Canvas(size: (240, 140), on_draw: \|g\| {` | Çağrı argümanı içinde kapanış gövdesi (satır sonu kuralı örneği) |
| 015 | 1255 | `let pi = 3.14159        // değişmez` | Değişmez bağlama; hatalı satırlar yorumda |
| 016 | 1273 | `let n: Int = 42` | Tür ekli bağlamalar |
| 017 | 1286 | `let a = 1          // geçerli` | Gölgeleme örneği; hatalı satırlar yorumda |
| 018 | 1294 | `let sinir = if ayarlar.buyuk { 100 } else { 10 }` | `if` ifadesiyle bağlama |
| 020 | 1325 | `let x = {` | Blok ifadesiyle bağlama |
| 021 | 1345 | `let s1 = "merhaba".to_string()` | Dizgi yöntemleri, taşıma ve `clone` |
| 030 | 1585 | `let iki_kat = \|x: Int\| x * 2` | Kapanış ifadeleri |
| 040 | 1884 | `if let Some(deger) = sozluk.get("anahtar") {` | `if let` deyimi |
| 042 | 1946 | `let ad = match durum {` | `match` ifadesi (koruma ve gövde desenleri) |
| 043 | 1966 | `var i = 0` | `while` döngüsü |
| 045 | 1989 | `loop {` | `loop` döngüsü, `break`/`continue` |
| 047 | 2021 | `let sonuc = hesapla({` | Çağrı argümanı olarak blok |
| 052 | 2170 | `if hata_var {` | `if`/`match` deyimleri, uyarı yok |
| 054 | 2232 | `let p = Nokta { x: 1.0, y: 2.0 }` | Yapı değişmezi ve `..p` güncelleme sözdizimi |
| 055 | 2246 | `let p = Nokta(x: 1.0, y: 2.0)` | Adlandırılmış argümanlı çağrı biçimi |
| 067 | 2731 | `let icerik = std.fs.read_string(yol).context("...")?` | `?` işleci içeren bağlama |
| 071 | 2940 | `var a = [1, 2, 3]` | Kopyala-yaz (CoW) anlatımı; üst düzey deyimler |
| 100 | 4071 | `let x: Tensor<Float32, [128, 784]> = Tensor.zeros()` | Tensör biçim türleri; hatalı satır yorumda |

## Ayrıştırıcının kapsadığı dil

Uyum testinin geçmesi için 0.1 ayrıştırıcısı referanstaki sözdiziminin tamamını kabul eder:

- öğeler: `fn`, `struct`, `enum`, `interface`, `impl`, `const`, `type`, `use` (`as`, `.*`),
  `mod`, `extern "c" { ... }`, `extern "c" fn`, `test`, `bench`, `actor` (alanlar ve
  yöntemler), `pub`/`unsafe`/`async` niteleyicileri, `@öznitelik(...)`'ler;
- deyimler: `let`/`var`, atama ve bileşik atama, `expect`, ifade deyimleri;
- ifadeler: tüm ikili/tekli işleçler, aralıklar (`..<`, `..=`), çağrı (adlandırılmış
  argümanlar, sonda kapanış bloğu), alan erişimi, demet indeksi (`d.2`), indeksleme
  (`a[i]`, `a[i, k]`), `?`, turbofish (`f::<T>()`), yapı değişmezleri, `.Varyant`,
  `if`/`if let`/`while`/`while let`/`for`/`loop`/etiketli döngüler/`par for ... reduce`,
  `match` (korumalı, gövde desenli, `|` desenli), kapanışlar, `unsafe`, `region`, `return`,
  `break`, `continue`, `self`, `await`, dizgi enterpolasyonu (`"{x}"`, biçim belirteçleri);
- desenler: joker, değişmez, aralık, demet, dilim, yol, gövde (`Some(v)`, `Dikdortgen(w, h)`),
  yapı (`Nokta { x, .. }`), `ad @ desen`, `|`;
- türler: yol türleri ve generikler (`List<Int>`, `Map<String, List<Int>>`, `Tensor<Float32, [B, 784]>`),
  demet, parantez, işaretçi (`*mut T`), fonksiyon türü (`fn(Int) -> Int`, `extern "c" fn`),
  `any`, `impl`, `let`/`inout` parametre ve dönüş modları, `with a + b` efekt yan tümceleri,
  `const` generik parametreleri;
- ileriye dönük sözdizimi (`actor`, `async`/`await`, `par for ... reduce`, `region`,
  `any`/`impl`, `with`, `grad`, `@gpu`, `@noalloc`, ...) **tanı üretmeden** ayrıştırılır;
  bunların anlamı 0.1'de denetlenmez (bkz. README "Bilinen sınırlar").

## Referanstan bilinçli sapmalar

Aşağıdaki noktalarda ayrıştırıcı, dilbilgisi metnindeki (§2.7, `grammar.ebnf`) bir kuralı
referansın kendi örnekleriyle çeliştiği için farklı uygular. Hepsi referanstaki geçerli
blokların tanısız ayrıştırılması için gereklidir ve gelecekte dilbilgisi metni buna göre
güncellenebilir.

1. **`?` satırı sürdürmez.** §2.7/2, `?` işlecini süreklilik belirteçleri arasında sayar.
   Oysa referans `let icerik = std.fs.read_string(yol)?` satırının ardından yeni bir deyim
   yazar (bloklar 039, 045, 067, 070 ve 105; satır 1834, 1990, 2731, 2828, 4245–4247).
   `?` süreklilik
   sayılsaydı iki deyim tek deyime birleşir ve `E0030` doğardı. Bu yüzden `?` sonrası satır
   sonu **bastırılmaz**; deyim biter.
2. **`use mod.*` içindeki `*` satırı sürdürmez.** `*` ikili işleç olarak süreklilik
   belirtecidir; ancak `use game.*` / `use ui.*` / `use py.*` (bloklar 103, 104, 105) bir
   öğedir ve ardından yeni satırda başka bir öğe gelir. Ayrıştırıcı, `.` ya da `::`
   sonrasındaki `*` işaretini **joker** sayar ve satırı sürdürmez. Gerçek çarpma işleci
   (`a *` + satır sonu + `b`) satırı sürdürmeye devam eder.
3. **İfade konumunda generik argümanlar yalnız turbofish ile yazılır.** `grammar.ebnf`
   `path_expr ::= IDENT [generic_args] ...` der. İfade içinde `a < b` karşılaştırmasıyla
   karışmaması için ayrıştırıcı, ifade konumunda generik argümanları yalnız
   `::<...>` biçiminde kabul eder (`.collect::<List<Int>>()`, `std.mem.size_of::<Kayit>()`).
   Referanstaki bütün örnekler bu biçimi kullanır. Tür konumunda `List<Int>` olağan
   yazımdır; `::IDENT` yol erişimi de `::<...>` ile generik alabilir.
4. **İndeksleme bir ifade listesi kabul eder.** `a[i, k]` (blok 102, matris çarpımı)
   `expr "[" expr { "," expr } "]"` olarak ayrıştırılır; `grammar.ebnf` tek indeks ifadesi
   gösterir. `a[i, k]`, `a[i, k, l]` geçerlidir; `a[i]` aynı kuralın tek elemanlı hâlidir.
5. **Zincirleme karşılaştırma reddedilir.** `a < b < c` ayrıştırılır ama `E0027` tanısı
   üretilir (dilbilgisi karşılaştırmayı tek işleç olarak tanımlar). Bu bir sözdizimi
   tanısıdır; anlam denetimi değildir.
6. **`;` deyim/öğe ayırıcı değildir.** `;` gördüğünde ayrıştırıcı `E0012` tanısı üretir ve
   ayrıştırmaya devam eder (§2.7 "Noktalı virgül kullanmak sözdizimi hatasıdır" ile uyumlu).
7. **Bağlamsal anahtar sözcükler.** `mut`, `null`, `borrow`, `inout`, `sink`, `as`, `test`,
   `bench`, `expect` sözlükte `ident` belirtecidir; ayrıştırıcı bunları yalnız beklediği
   yerde anahtar sözcük gibi yorumlar. Böylece bu adlar değişken/alan adı olarak da
   kullanılabilir (`mut` yalnız `*mut`, `&mut`, parametre modunda özeldir).
8. **Blok içindeki parantezler (§2.7 "Önemli ayrım").** `(` / `[` içindeki satır sonları
   bastırılır; ancak bu aralıkta bir `{ ... }` bloğu varsa blok içindeki satır sonları
   korunur. Referans bu durumu açıkça ister (Canvas kapanışı örneği, blok 005); sözlük
   çözümleyici bunu `{`/`}` derinliği ile izler.

## 0.1'de henüz denetlenmeyenler

Uyum testi yalnız **sözdizimini** ölçer. Referansın anlamsal kuralları (tür denetimi,
ödünç/ömür denetimi, efekt denetimi, `@noalloc`, biçim (shape) denetimi, `E01xx`–`E05xx`
tanıları) 0.1'de yoktur; bloklardaki `// HATA: ... (E03xx)` gibi yorumlar da bu yüzden
yalnızca yorumdur ve ayrıştırıcı onları görmez. Bu kurallar sonraki sürümlerin
(`cantle-hir`, `cantle-types`, `cantle-borrow`, `cantle-effects`) işidir; bkz.
[`README.md`](README.md) yol haritası.
