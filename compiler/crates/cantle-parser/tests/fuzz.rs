//! Rastgele bozulmuş kaynaklarla çökme olmadığını doğrulayan deterministik test.
//!
//! Tohumlu bir üreteç (LCG) kullanır; her çalıştırmada aynı girdileri üretir.
//! Bozulmuş kaynaklar `lex`, `parse` ve `parse_fragment`'ten geçirilir ve şu
//! değişmezler denetlenir:
//!   * panik yok,
//!   * tüm konumlar (span) kaynağın sınırları içinde ve karakter sınırında,
//!   * tanı sayısı üst sınırı aşmıyor,
//!   * ağaç dökümü ve JSON dökümü üretilebiliyor.

use cantle_lexer::lex;
use cantle_parser::{parse, parse_fragment, Element, Node};

/// Tanı üst sınırı: ayrıştırıcı 64 tanıdan sonra tek bir "çok fazla hata"
/// tanısı ekleyip durur (bkz. `parser.rs` `MAX_DIAGNOSTICS`).
const TANI_SINIRI: usize = 65;

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407)
            | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 11
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
}

const HARFLER: &[char] = &[
    'a', 'b', 'x', 'Z', '0', '1', '9', '_', 'ğ', 'ş', 'ü', 'ç', 'ö', 'ı', 'İ', ' ', '\n', '\t',
    '(', ')', '{', '}', '[', ']', '<', '>', ';', ':', ',', '.', '!', '?', '+', '-', '*', '/', '%',
    '&', '|', '^', '~', '=', '@', '\'', '"', '\\', '`', '$', '#', '…',
];

const EKLER: &[&str] = &[
    "fn ", "let ", "var ", "match ", "if ", "else ", "while ", "for ", "in ", "return ", "break ",
    "continue ", "struct ", "enum ", "impl ", "use ", "mod ", "actor ", "region ", "par ", "with ",
    "async ", "await ", "extern \"c\" ", "test ", "expect ", "null", "mut ", "borrow ", "inout ",
    "any ", "impl ", "self", "true", "false", "{", "}", "(", ")", "[", "]", "<", ">", "::<", "->",
    "=>", "..<", "..=", "..", "|x|", "||", "\"metin\"", "\"a {b} c\"", "'a", "r\"ham\"", "0x1F",
    "1_000", "3.14", "1e-3", "?", ".", ":", "=", "+=", "@gpu", "@derive(Eq, Clone)", "@export(c)",
    "\n", "  ",
];

fn denetle(src: &str, json_dene: bool) {
    // ---- sözlük çözümleme ----
    let lr = lex(src);
    for t in &lr.tokens {
        assert!(
            t.span.start <= t.span.end && t.span.end <= src.len(),
            "belirteç konumu kaynağın dışında: {:?} (uzunluk {})",
            t.span,
            src.len()
        );
        assert!(
            src.is_char_boundary(t.span.start) && src.is_char_boundary(t.span.end),
            "belirteç konumu karakter sınırında değil: {:?}",
            t.span
        );
        let _ = t.text(src);
    }
    for d in &lr.diagnostics {
        assert!(
            d.span.start <= d.span.end && d.span.end <= src.len(),
            "sözlük tanısı kaynağın dışında: {:?}",
            d.span
        );
        assert!(src.is_char_boundary(d.span.start) && src.is_char_boundary(d.span.end));
    }

    // ---- ayrıştırma (tam program) ----
    let r = parse(src, "fuzz.cnt");
    assert!(
        r.diagnostics.len() <= TANI_SINIRI,
        "tanı sayısı sınırı aştı: {} > {}",
        r.diagnostics.len(),
        TANI_SINIRI
    );
    for d in &r.diagnostics {
        assert!(
            d.span.start <= d.span.end && d.span.end <= src.len(),
            "tanı konumu kaynağın dışında: {:?}",
            d.span
        );
        assert!(src.is_char_boundary(d.span.start) && src.is_char_boundary(d.span.end));
    }
    agac_denetle(&r.tree.root, src);
    let _ = r.tree.dump(src);
    if json_dene {
        let json = r.tree.dump_json(src);
        assert!(json.starts_with('{') && json.ends_with('}'), "JSON çerçevesi bozuk");
        assert!(json_dengeli(&json), "JSON dengeli değil: {}", &json[..json.len().min(200)]);
    }

    // ---- ayrıştırma (deyim parçası) ----
    let rf = parse_fragment(src, "fuzz.cnt");
    assert!(rf.diagnostics.len() <= TANI_SINIRI);
    for d in &rf.diagnostics {
        assert!(d.span.start <= d.span.end && d.span.end <= src.len());
        assert!(src.is_char_boundary(d.span.start) && src.is_char_boundary(d.span.end));
    }
    agac_denetle(&rf.tree.root, src);
}

fn agac_denetle(n: &Node, src: &str) {
    assert!(
        n.span.start <= n.span.end && n.span.end <= src.len(),
        "düğüm konumu kaynağın dışında: {:?} ({})",
        n.span,
        n.kind.name()
    );
    assert!(
        src.is_char_boundary(n.span.start) && src.is_char_boundary(n.span.end),
        "düğüm konumu karakter sınırında değil: {:?}",
        n.span
    );
    for c in &n.children {
        match c {
            Element::Node(cn) => agac_denetle(cn, src),
            Element::Token(t) => {
                assert!(t.span.start <= t.span.end && t.span.end <= src.len());
                assert!(src.is_char_boundary(t.span.start) && src.is_char_boundary(t.span.end));
            }
        }
    }
}

/// Kaba ama yeterli JSON denge denetimi: tırnak içi dizgeleri atlayarak
/// süslü/köşeli parantezlerin dengesine ve dizge kapanışına bakar.
fn json_dengeli(s: &str) -> bool {
    let mut depth: i64 = 0;
    let mut in_str = false;
    let mut esc = false;
    for c in s.chars() {
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0 && !in_str
}

fn tohumlar() -> Vec<String> {
    let mut v: Vec<String> = vec![
        "fn main() {\n    let ad = \"dünya\"\n    print(\"Merhaba, {ad}!\")\n}\n".to_string(),
        "struct Nokta { x: Float, y: Float }\nimpl Nokta {\n    fn uzaklik(self, diger: Nokta) -> Float {\n        let dx = self.x - diger.x\n        (dx * dx).sqrt()\n    }\n}\n".to_string(),
        "fn alan(s: Sekil) -> Float {\n    match s {\n        Daire(r) => 3.14 * r * r,\n        Dikdortgen(w, h) => w * h,\n        _ => 0.0,\n    }\n}\n".to_string(),
        "use std.io.print\nuse game.*\nmod geo\nconst PI: Float = 3.14159\ntype Sayilar = List<Int>\n".to_string(),
        "actor Sayac {\n    let adet: Int = 0\n    async fn artir(borrow self) -> Int {\n        await self.oku()\n    }\n}\n".to_string(),
        "fn paralel(n: Int) -> Int {\n    par for i in 0..<n reduce toplam += i\n}\n".to_string(),
        "@gpu\nfn topla(a: Tensor<Float32, [B, 784]>, b: Tensor<Float32, [B, 784]>) -> Tensor<Float32, [B, 784]> {\n    a + b\n}\n".to_string(),
        "extern \"c\" {\n    fn topla(a: Int, b: Int) -> Int\n}\nfn sarmal(x: Int) -> Int {\n    unsafe { topla(x, 1) }\n}\n".to_string(),
        "fn f(x: Option<Int>) -> Int {\n    if let Some(v) = x {\n        v\n    } else {\n        0\n    }\n}\n".to_string(),
        "fn kapat(g: Canvas) {\n    let cizim = Canvas(size: (240, 140), on_draw: |g| {\n        g.clear()\n        g.line(1, 2)\n    })\n    let sonuc = hesapla({\n        let a = 1\n        let b = 2\n        a + b\n    })\n}\n".to_string(),
        "test \"toplama\" {\n    expect 1 + 1 == 2\n}\nbench \"dongu\" {\n    for i in 0..<100 { }\n}\n".to_string(),
    ];
    // Örnek dosyalar varsa onları da tohum olarak ekle.
    let kok = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    for ad in ["merhaba.cnt", "tur.cnt"] {
        if let Ok(s) = std::fs::read_to_string(kok.join("examples").join(ad)) {
            v.push(s);
        }
    }
    v
}

fn boz(chars: &mut Vec<char>, rng: &mut Rng) {
    if chars.is_empty() {
        chars.push('x');
        return;
    }
    match rng.below(8) {
        0 => {
            // tek karakter değiştir
            let i = rng.below(chars.len());
            chars[i] = HARFLER[rng.below(HARFLER.len())];
        }
        1 => {
            // aralık sil
            let a = rng.below(chars.len());
            let b = (a + 1 + rng.below(12)).min(chars.len());
            chars.drain(a..b);
        }
        2 => {
            // parça ekle
            let i = rng.below(chars.len() + 1);
            let ek = EKLER[rng.below(EKLER.len())];
            for (k, c) in ek.chars().enumerate() {
                chars.insert(i + k, c);
            }
        }
        3 => {
            // aralığı çoğalt
            let a = rng.below(chars.len());
            let b = (a + 1 + rng.below(24)).min(chars.len());
            let kopya: Vec<char> = chars[a..b].to_vec();
            let i = rng.below(chars.len() + 1);
            for (k, c) in kopya.into_iter().enumerate() {
                chars.insert(i + k, c);
            }
        }
        4 => {
            // kısalt
            let n = rng.below(chars.len());
            chars.truncate(n);
        }
        5 => {
            // iki karakteri yer değiştir
            let a = rng.below(chars.len());
            let b = rng.below(chars.len());
            chars.swap(a, b);
        }
        6 => {
            // rastgele karakter ekle
            let i = rng.below(chars.len() + 1);
            chars.insert(i, HARFLER[rng.below(HARFLER.len())]);
        }
        _ => {
            // rastgele karakter sil
            let i = rng.below(chars.len());
            chars.remove(i);
        }
    }
}

#[test]
fn bozulmus_kaynaklar_cokmez() {
    let tohumlar = tohumlar();
    let mut rng = Rng::new(0xC0FFEE_1234_5678);
    let mut toplam = 0usize;
    for (ti, tohum) in tohumlar.iter().enumerate() {
        for tur in 0..240 {
            let mut chars: Vec<char> = tohum.chars().collect();
            let adim = 1 + rng.below(6);
            for _ in 0..adim {
                boz(&mut chars, &mut rng);
            }
            let src: String = chars.into_iter().collect();
            denetle(&src, (ti + tur) % 25 == 0);
            toplam += 1;
        }
    }
    println!("fuzz: {} bozulmuş kaynak denendi", toplam);
    assert!(toplam >= 3000);
}

#[test]
fn belirtec_corbasi_cokmez() {
    let mut rng = Rng::new(0xDEAD_BEEF_0BAD_F00D);
    for tur in 0..400 {
        let n = 1 + rng.below(40);
        let mut src = String::new();
        for _ in 0..n {
            src.push_str(EKLER[rng.below(EKLER.len())]);
            if rng.below(3) == 0 {
                src.push('\n');
            } else if rng.below(2) == 0 {
                src.push(' ');
            }
        }
        denetle(&src, tur % 20 == 0);
    }
}

#[test]
fn ayrac_seli_cokmez() {
    let mut rng = Rng::new(0x5EED_5EED_5EED_5EED);
    let ayraclar = ['(', ')', '{', '}', '[', ']', '<', '>', ',', ';', ':', '.', '|', '&', '"', '\''];
    for _ in 0..200 {
        let n = 1 + rng.below(80);
        let mut src = String::new();
        for _ in 0..n {
            src.push(ayraclar[rng.below(ayraclar.len())]);
        }
        denetle(&src, false);
    }
}

#[test]
fn asiri_ic_ice_yapilar_cokmez() {
    // Ayrıştırıcı 128 seviyeden sonra E0028 ile durur; yığın taşmamalıdır.
    for derinlik in [130usize, 300, 1000] {
        let ac: String = "(".repeat(derinlik);
        let kapa: String = ")".repeat(derinlik);
        let kaynaklar = [
            format!("fn f() -> Int {{ {ac}1{kapa} }}"),
            format!("fn f() -> Bool {{ {}true }}", "!".repeat(derinlik)),
            format!("fn f() -> Int {{ {}1 }}", "-".repeat(derinlik)),
            format!("fn f() {{ {ac}{kapa} }}"),
            format!("fn f() -> {}Int{} {{ 1 }}", "List<".repeat(derinlik), ">".repeat(derinlik)),
            format!("fn f() {{ {}1{} }}", "{".repeat(derinlik), "}".repeat(derinlik)),
            format!("fn f() {{ {}x{} }}", "[".repeat(derinlik), "]".repeat(derinlik)),
            format!("fn f() {{ let x = {}a{} }}", "if x { ".repeat(derinlik), " }".repeat(derinlik)),
        ];
        for src in &kaynaklar {
            denetle(src, false);
            let r = parse(src, "derin.cnt");
            assert!(
                r.diagnostics.iter().any(|d| d.code == "E0028"),
                "derinlik {} için E0028 bekleniyordu: {}",
                derinlik,
                src.chars().take(40).collect::<String>()
            );
        }
    }
}

#[test]
fn gecerli_kaynaklar_tanili_kalir() {
    // Bozma testlerinin yanında, tohumların kendisi temiz ayrıştırılmalı.
    for t in tohumlar() {
        let r = parse(&t, "tohum.cnt");
        assert!(r.diagnostics.is_empty(), "tohum tanı üretti: {:?}", r.diagnostics);
    }
}
