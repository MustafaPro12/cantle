//! `cantle` komut satırı aracının uçtan uca testleri.
//!
//! Her test gerçek ikiliyi (`CARGO_BIN_EXE_cantle`) çalıştırır; çıktı, tanı
//! biçimi, JSON biçimi ve çıkış kodları denetlenir.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const IKILI: &str = env!("CARGO_BIN_EXE_cantle");

fn repo_koku() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn ornek(ad: &str) -> Option<PathBuf> {
    let p = repo_koku().join("examples").join(ad);
    if p.exists() {
        Some(p)
    } else {
        None
    }
}

fn calistir(args: &[&str]) -> Output {
    Command::new(IKILI)
        .args(args)
        .output()
        .expect("cantle çalıştırılamadı")
}

fn calistir_girdi(args: &[&str], girdi: &str) -> Output {
    let mut cocuk = Command::new(IKILI)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cantle başlatılamadı");
    cocuk
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(girdi.as_bytes())
        .expect("stdin'e yazılamadı");
    cocuk.wait_with_output().expect("cantle beklenemedi")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn kod(o: &Output) -> i32 {
    o.status.code().unwrap_or(-1)
}

/// Test için geçici kaynak dosyası yazar ve yolunu döndürür.
fn gecici(ad: &str, icerik: &str) -> PathBuf {
    let yol = std::env::temp_dir().join(format!(
        "cantle_cli_test_{}_{}.cnt",
        std::process::id(),
        ad
    ));
    std::fs::write(&yol, icerik).expect("geçici dosya yazılamadı");
    yol
}

fn yol_str(p: &Path) -> &str {
    p.to_str().expect("yol UTF-8 olmalı")
}

// ------------------------------------------------------------ küçük JSON okuyucu --

struct Json<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Json<'a> {
    fn bosluk(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }
    fn bak(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    fn dize(&mut self) -> bool {
        if self.bak() != Some(b'"') {
            return false;
        }
        self.i += 1;
        while let Some(c) = self.bak() {
            self.i += 1;
            match c {
                b'"' => return true,
                b'\\' => {
                    let e = match self.bak() {
                        Some(e) => e,
                        None => return false,
                    };
                    self.i += 1;
                    match e {
                        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => {}
                        b'u' => {
                            for _ in 0..4 {
                                match self.bak() {
                                    Some(h) if h.is_ascii_hexdigit() => self.i += 1,
                                    _ => return false,
                                }
                            }
                        }
                        _ => return false,
                    }
                }
                c if c < 0x20 => return false,
                _ => {}
            }
        }
        false
    }
    fn sayi(&mut self) -> bool {
        let bas = self.i;
        if self.bak() == Some(b'-') {
            self.i += 1;
        }
        while matches!(self.bak(), Some(c) if c.is_ascii_digit()) {
            self.i += 1;
        }
        if self.i == bas {
            return false;
        }
        if self.bak() == Some(b'.') {
            self.i += 1;
            while matches!(self.bak(), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
            }
        }
        if matches!(self.bak(), Some(b'e') | Some(b'E')) {
            self.i += 1;
            if matches!(self.bak(), Some(b'+') | Some(b'-')) {
                self.i += 1;
            }
            while matches!(self.bak(), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
            }
        }
        true
    }
    fn dizi(&mut self) -> bool {
        self.i += 1; // [
        self.bosluk();
        if self.bak() == Some(b']') {
            self.i += 1;
            return true;
        }
        loop {
            self.bosluk();
            if !self.deger() {
                return false;
            }
            self.bosluk();
            match self.bak() {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return true;
                }
                _ => return false,
            }
        }
    }
    fn nesne(&mut self) -> bool {
        self.i += 1; // {
        self.bosluk();
        if self.bak() == Some(b'}') {
            self.i += 1;
            return true;
        }
        loop {
            self.bosluk();
            if !self.dize() {
                return false;
            }
            self.bosluk();
            if self.bak() != Some(b':') {
                return false;
            }
            self.i += 1;
            self.bosluk();
            if !self.deger() {
                return false;
            }
            self.bosluk();
            match self.bak() {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return true;
                }
                _ => return false,
            }
        }
    }
    fn deger(&mut self) -> bool {
        self.bosluk();
        match self.bak() {
            Some(b'{') => self.nesne(),
            Some(b'[') => self.dizi(),
            Some(b'"') => self.dize(),
            Some(b't') => {
                self.i += 4;
                true
            }
            Some(b'f') => {
                self.i += 5;
                true
            }
            Some(b'n') => {
                self.i += 4;
                true
            }
            Some(_) => self.sayi(),
            None => false,
        }
    }
}

/// Metnin tamamı tek bir geçerli JSON belgesi mi?
fn json_gecerli(s: &str) -> bool {
    let mut j = Json {
        b: s.as_bytes(),
        i: 0,
    };
    j.bosluk();
    if !j.deger() {
        return false;
    }
    j.bosluk();
    j.i == j.b.len()
}

// ------------------------------------------------------------------ sürüm/yardım --

#[test]
fn surum_bayraklari() {
    for bayrak in ["--version", "-V", "version"] {
        let o = calistir(&[bayrak]);
        assert_eq!(kod(&o), 0, "{}: çıkış kodu", bayrak);
        let s = stdout(&o);
        assert!(
            s.starts_with("cantle 0.1.0"),
            "{}: beklenmeyen sürüm satırı: {:?}",
            bayrak,
            s
        );
        assert!(s.contains("derleyici iskeleti"), "{}: {:?}", bayrak, s);
        assert!(stderr(&o).is_empty());
    }
}

#[test]
fn yardim_bayraklari_turkce() {
    for bayrak in ["--help", "-h", "help", "yardım"] {
        let o = calistir(&[bayrak]);
        assert_eq!(kod(&o), 0, "{}: çıkış kodu", bayrak);
        let s = stdout(&o);
        for parca in [
            "KULLANIM",
            "KOMUTLAR",
            "SEÇENEKLER",
            "ÇIKIŞ KODLARI",
            "lex",
            "parse",
            "check",
            "--json",
            "cantle check examples/merhaba.cnt",
        ] {
            assert!(s.contains(parca), "{}: yardımda `{}` yok", bayrak, parca);
        }
    }
}

#[test]
fn argumentsiz_cagri_kullanim_hatasi_verir() {
    let o = calistir(&[]);
    assert_eq!(kod(&o), 2);
    assert!(stdout(&o).is_empty());
    assert!(stderr(&o).contains("KULLANIM"), "{}", stderr(&o));
}

#[test]
fn bilinmeyen_komut() {
    let o = calistir(&["derle", "x.cnt"]);
    assert_eq!(kod(&o), 2);
    assert!(stderr(&o).contains("bilinmeyen komut `derle`"), "{}", stderr(&o));
}

#[test]
fn bilinmeyen_secenek() {
    let f = gecici("secenek", "fn main() {}\n");
    let o = calistir(&["check", "--parlak", yol_str(&f)]);
    assert_eq!(kod(&o), 2);
    assert!(stderr(&o).contains("bilinmeyen seçenek `--parlak`"), "{}", stderr(&o));
}

#[test]
fn eksik_ve_fazla_arguman() {
    let o = calistir(&["check"]);
    assert_eq!(kod(&o), 2);
    assert!(stderr(&o).contains("dosya yolu gerekli"), "{}", stderr(&o));

    let f = gecici("fazla", "fn main() {}\n");
    let o = calistir(&["check", yol_str(&f), "ikinci.cnt"]);
    assert_eq!(kod(&o), 2);
    assert!(stderr(&o).contains("tek dosya"), "{}", stderr(&o));
}

#[test]
fn olmayan_dosya() {
    let o = calistir(&["check", "/tmp/cantle_boyle_bir_dosya_yok_12345.cnt"]);
    assert_eq!(kod(&o), 2);
    assert!(stderr(&o).contains("okunamadı"), "{}", stderr(&o));
}

// ---------------------------------------------------------------------- örnekler --

#[test]
fn ornek_dosyalar_temiz_raporlanir() {
    for ad in ["merhaba.cnt", "tur.cnt"] {
        let Some(yol) = ornek(ad) else {
            eprintln!("{} bulunamadı; örnek testi atlandı", ad);
            continue;
        };
        let o = calistir(&["check", yol_str(&yol)]);
        assert_eq!(kod(&o), 0, "{}: {}\n{}", ad, stdout(&o), stderr(&o));
        assert!(
            stdout(&o).trim_end().ends_with(": hata yok"),
            "{}: beklenmeyen çıktı: {:?}",
            ad,
            stdout(&o)
        );
        assert!(stderr(&o).is_empty(), "{}: {}", ad, stderr(&o));
    }
}

// ------------------------------------------------------------------------- check --

#[test]
fn check_temiz_kaynak() {
    let f = gecici("temiz", "fn main() {\n    let x = 1\n    print(\"{x}\")\n}\n");
    let o = calistir(&["check", yol_str(&f)]);
    assert_eq!(kod(&o), 0, "{}\n{}", stdout(&o), stderr(&o));
    let s = stdout(&o);
    assert!(s.contains(yol_str(&f)), "{}", s);
    assert!(s.trim_end().ends_with(": hata yok"), "{}", s);
    assert!(stderr(&o).is_empty());
}

#[test]
fn check_hatali_kaynak_ve_turkce_tani() {
    let f = gecici("noktalivirgul", "fn main() {\n    let a = 1;\n    let b = 2\n}\n");
    let o = calistir(&["check", yol_str(&f)]);
    assert_eq!(kod(&o), 1, "{}\n{}", stdout(&o), stderr(&o));
    let e = stderr(&o);
    assert!(e.contains("hata[E0012]"), "{}", e);
    assert!(e.contains("-->"), "{}", e);
    assert!(e.contains("noktalı virgül"), "{}", e);
    assert!(e.contains("bu noktalı virgülü kaldırın"), "{}", e);
    assert!(stdout(&o).contains("1 hata"), "{}", stdout(&o));
}

#[test]
fn check_yardim_satiri_icerir() {
    let f = gecici("zincir", "fn f() -> Bool {\n    1 < 2 < 3\n}\n");
    let o = calistir(&["check", yol_str(&f)]);
    assert_eq!(kod(&o), 1);
    let e = stderr(&o);
    assert!(e.contains("hata[E0027]"), "{}", e);
    assert!(e.contains("yardım:"), "{}", e);
    assert!(e.contains("a < b && b < c"), "{}", e);
}

#[test]
fn check_json_ciktisi() {
    let f = gecici("temizjson", "fn main() {\n    let x = 1\n}\n");
    let o = calistir(&["check", "--json", yol_str(&f)]);
    assert_eq!(kod(&o), 0);
    let s = stdout(&o);
    assert!(json_gecerli(&s), "geçersiz JSON: {}", s);
    assert!(s.contains("\"dosya\":"), "{}", s);
    assert!(s.contains("\"tanılar\":[]"), "{}", s);
    assert!(s.contains("\"hata\":0"), "{}", s);
    assert!(s.contains("\"uyarı\":0"), "{}", s);
}

#[test]
fn check_json_hatali_kaynak() {
    let f = gecici("hatalijson", "fn main() {\n    let = 2\n}\n");
    let o = calistir(&["check", "--json", yol_str(&f)]);
    assert_eq!(kod(&o), 1);
    let s = stdout(&o);
    assert!(json_gecerli(&s), "geçersiz JSON: {}", s);
    assert!(s.contains("\"kod\":\"E00"), "{}", s);
    assert!(!s.contains("\"hata\":0"), "{}", s);
    // İnsan okunur tanı JSON'da stderr'e değil stdout'a gider.
    assert!(stderr(&o).is_empty(), "{}", stderr(&o));
}

#[test]
fn check_stdin_okur() {
    let o = calistir_girdi(&["check", "--json", "-"], "fn main() {\n    let x = 1\n}\n");
    assert_eq!(kod(&o), 0, "{}\n{}", stdout(&o), stderr(&o));
    let s = stdout(&o);
    assert!(json_gecerli(&s), "{}", s);
    assert!(s.contains("\"dosya\":\"<stdin>\""), "{}", s);
}

// ------------------------------------------------------------------------- parse --

#[test]
fn parse_agac_dokumu() {
    let f = gecici("agac", "fn main() {\n    let x = 1\n}\n");
    let o = calistir(&["parse", yol_str(&f)]);
    assert_eq!(kod(&o), 0, "{}\n{}", stdout(&o), stderr(&o));
    let s = stdout(&o);
    assert!(s.contains("(program"), "{}", s);
    assert!(s.contains("(fn_item"), "{}", s);
    assert!(s.contains("(let_stmt"), "{}", s);
    assert!(stderr(&o).is_empty());
}

#[test]
fn parse_json_ciktisi() {
    let Some(yol) = ornek("tur.cnt") else {
        eprintln!("tur.cnt yok; test atlandı");
        return;
    };
    let o = calistir(&["parse", "--json", yol_str(&yol)]);
    assert_eq!(kod(&o), 0, "{}\n{}", stdout(&o), stderr(&o));
    let s = stdout(&o);
    assert!(json_gecerli(&s), "geçersiz JSON: {}", &s[..s.len().min(300)]);
    assert!(s.contains("\"ağaç\":"), "{}", &s[..s.len().min(300)]);
    assert!(s.contains("\"tur\":\"program\""), "{}", &s[..s.len().min(300)]);
    assert!(s.contains("\"çocuklar\":"), "{}", &s[..s.len().min(300)]);
    assert!(s.contains("\"tanılar\":[]"), "{}", &s[..s.len().min(300)]);
    assert!(stderr(&o).is_empty());
}

#[test]
fn parse_hatali_kaynak_json() {
    let f = gecici("hataliagac", "fn main() {\n    let x = (\n}\n");
    let o = calistir(&["parse", "--json", yol_str(&f)]);
    assert_eq!(kod(&o), 1);
    let s = stdout(&o);
    assert!(json_gecerli(&s), "geçersiz JSON: {}", &s[..s.len().min(300)]);
    assert!(s.contains("\"tanılar\":[{"), "{}", &s[..s.len().min(300)]);
    assert!(s.contains("\"kod\":\"E00"), "{}", &s[..s.len().min(300)]);
}

// --------------------------------------------------------------------------- lex --

#[test]
fn lex_belirtecleri_listeler() {
    let f = gecici("lex", "fn main() {\n    let ad = \"dünya\"\n}\n");
    let o = calistir(&["lex", yol_str(&f)]);
    assert_eq!(kod(&o), 0, "{}\n{}", stdout(&o), stderr(&o));
    let s = stdout(&o);
    assert!(s.contains("fn"), "{}", s);
    assert!(s.contains("ident"), "{}", s);
    assert!(s.contains("string"), "{}", s);
    assert!(s.contains("dünya"), "{}", s);
    // `satır:sütun` biçimi: ilk belirteç 1:1
    assert!(s.lines().next().unwrap_or("").trim_start().starts_with("1:1"), "{}", s);
    assert!(stderr(&o).is_empty());
}

#[test]
fn lex_json_ciktisi() {
    let f = gecici("lexjson", "fn main() {}\n");
    let o = calistir(&["lex", "--json", yol_str(&f)]);
    assert_eq!(kod(&o), 0);
    let s = stdout(&o);
    assert!(json_gecerli(&s), "geçersiz JSON: {}", s);
    assert!(s.contains("\"belirteçler\":[{"), "{}", s);
    assert!(s.contains("\"tur\":\"fn\""), "{}", s);
    assert!(s.contains("\"satır\":1"), "{}", s);
    assert!(s.contains("\"sütun\":1"), "{}", s);
}

#[test]
fn lex_sozluk_hatasi() {
    let f = gecici("lexhata", "fn main() {\n    let s = \"kapanmamış\n}\n");
    let o = calistir(&["lex", yol_str(&f)]);
    assert_eq!(kod(&o), 1, "{}\n{}", stdout(&o), stderr(&o));
    let e = stderr(&o);
    assert!(e.contains("hata[E00"), "{}", e);
    assert!(e.contains("-->"), "{}", e);
}

#[test]
fn lex_stdin_okur() {
    let o = calistir_girdi(&["lex", "-"], "let x = 1\n");
    assert_eq!(kod(&o), 0, "{}\n{}", stdout(&o), stderr(&o));
    let s = stdout(&o);
    assert!(s.contains("let"), "{}", s);
    assert!(s.contains("int"), "{}", s);
}
