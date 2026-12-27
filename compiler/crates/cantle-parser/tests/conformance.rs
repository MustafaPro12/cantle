//! Uyum (conformance) testi.
//!
//! `docs/reference/Cantle-Dil-Referansi.md` içindeki tüm ```cnt blokları
//! çıkarılır ve Cantle 0.1 ayrıştırıcısından geçirilir. Blok bir tam program
//! değil de deyim/ifade parçasıysa `fn __parca() { ... }` gövdesine sarılıp
//! yeniden denenir. Beklenen sonuç: 106/106 blok, sıfır tanı.
//!
//! Ayrıntılar ve gerekçeler: `compiler/CONFORMANCE.md`.

use std::path::PathBuf;

use cantle_diag::Renderer;
use cantle_parser::{parse, ParseResult};

/// Depo kökü: `compiler/crates/cantle-parser` → üç üst dizin.
fn repo_koku() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn referans_yolu() -> PathBuf {
    repo_koku().join("docs/reference/Cantle-Dil-Referansi.md")
}

/// Markdown içindeki ```cnt çitli blokları (başlangıç satırı, gövde) olarak döndürür.
fn cnt_bloklari(md: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut satirlar = md.lines().enumerate();
    while let Some((i, satir)) = satirlar.next() {
        if satir.trim_start().starts_with("```cnt") {
            let mut govde = String::new();
            for (_, l) in satirlar.by_ref() {
                if l.trim_start().starts_with("```") {
                    break;
                }
                govde.push_str(l);
                govde.push('\n');
            }
            out.push((i + 1, govde));
        }
    }
    out
}

fn ozet(r: &ParseResult, src: &str) -> String {
    let renderer = Renderer::new("referans.cnt", src);
    renderer.render_all(&r.diagnostics)
}

#[test]
fn referans_bloklari_temiz_ayristirilir() {
    let yol = referans_yolu();
    let md = match std::fs::read_to_string(&yol) {
        Ok(s) => s,
        Err(e) => {
            // Derleyici klasörü depodan ayrı kopyalanmışsa referans belge yoktur.
            eprintln!("uyum testi atlandı: {} okunamadı ({})", yol.display(), e);
            return;
        }
    };
    let bloklar = cnt_bloklari(&md);
    assert_eq!(
        bloklar.len(),
        106,
        "referans belgedeki ```cnt blok sayısı değişti; CONFORMANCE.md güncellenmeli"
    );

    let mut tam = 0usize;
    let mut parca = 0usize;
    let mut hatali: Vec<String> = Vec::new();

    for (satir, blok) in &bloklar {
        let r = parse(blok, "referans.cnt");
        if r.diagnostics.is_empty() {
            tam += 1;
            continue;
        }
        // Deyim/ifade parçası olabilir: bir fonksiyon gövdesine sarıp dene.
        let sarili = format!("fn __parca() {{\n{blok}}}\n");
        let r2 = parse(&sarili, "referans.cnt");
        if r2.diagnostics.is_empty() {
            parca += 1;
        } else {
            hatali.push(format!(
                "--- blok satır {} ---\n{}\n(tam program olarak: {})\n(sarılı olarak: {})",
                satir,
                blok,
                ozet(&r, blok),
                ozet(&r2, &sarili)
            ));
        }
    }

    assert!(
        hatali.is_empty(),
        "{} blok ayrıştırılamadı:\n{}",
        hatali.len(),
        hatali.join("\n")
    );
    assert_eq!(tam, 86, "tam program olarak ayrıştırılan blok sayısı değişti");
    assert_eq!(parca, 20, "gövdeye sarılarak ayrıştırılan blok sayısı değişti");
    assert_eq!(tam + parca, bloklar.len());

    println!(
        "uyum: {}/{} blok tanısız ({} tam program, {} deyim/ifade parçası)",
        tam + parca,
        bloklar.len(),
        tam,
        parca
    );
}

#[test]
fn ornek_dosyalar_temiz_ayristirilir() {
    for ad in ["merhaba.cnt", "tur.cnt"] {
        let yol = repo_koku().join("examples").join(ad);
        let src = std::fs::read_to_string(&yol)
            .unwrap_or_else(|e| panic!("{} okunamadı: {}", yol.display(), e));
        let r = parse(&src, ad);
        assert!(
            r.diagnostics.is_empty(),
            "{}: beklenmeyen tanılar:\n{}",
            ad,
            ozet(&r, &src)
        );
        assert!(r.tree.root.children.len() >= 2, "{}: ağaç boş görünüyor", ad);
    }
}

#[test]
fn parca_sarma_bicimi_calisir() {
    // Testin dayandığı sarma kuralının kendisi: üst düzey deyim hata verir,
    // gövdeye sarılınca temiz ayrıştırılır.
    let parca = "let a = 1\nlet b = 2\na + b\n";
    let disarida = parse(parca, "parca.cnt");
    assert!(disarida.has_errors(), "üst düzey deyim hata vermeliydi");
    let icerde = parse(&format!("fn __parca() {{\n{parca}}}\n"), "parca.cnt");
    assert!(
        icerde.diagnostics.is_empty(),
        "{}",
        ozet(&icerde, parca)
    );
}
