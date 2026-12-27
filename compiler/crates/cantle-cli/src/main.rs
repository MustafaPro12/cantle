//! `cantle` komut satırı aracı — Cantle 0.1 derleyici iskeleti.
//!
//! Komutlar: `lex`, `parse`, `check`, `help`/`--help`, `version`/`--version`.
//! 0.1 iskeleti yalnızca sözlük çözümleme ve sözdizimi denetimi yapar; anlam
//! çözümlemesi, tür denetimi ve kod üretimi henüz yoktur.

use std::io::{Read, Write};
use std::process::ExitCode;

use cantle_diag::{json_string, LineIndex, Renderer};
use cantle_lexer::lex;
use cantle_parser::parse;

const SURUM: &str = env!("CARGO_PKG_VERSION");

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprint!("{}", yardim_metni());
        return ExitCode::from(2);
    }
    if args
        .iter()
        .any(|a| a == "-h" || a == "--help" || a == "help" || a == "yardım")
    {
        print!("{}", yardim_metni());
        return ExitCode::SUCCESS;
    }
    if args
        .iter()
        .any(|a| a == "-V" || a == "--version" || a == "version" || a == "sürüm")
    {
        println!("{}", surum_satiri());
        return ExitCode::SUCCESS;
    }
    let mut json = false;
    let mut positional: Vec<String> = Vec::new();
    for a in &args {
        match a.as_str() {
            "--json" => json = true,
            "-" => positional.push(a.clone()),
            s if s.starts_with('-') => {
                eprintln!("hata: bilinmeyen seçenek `{}`", s);
                eprintln!("kullanım için `cantle --help` yazın");
                return ExitCode::from(2);
            }
            _ => positional.push(a.clone()),
        }
    }
    if positional.is_empty() {
        eprintln!("hata: komut bekleniyordu (lex, parse veya check)");
        eprintln!("kullanım için `cantle --help` yazın");
        return ExitCode::from(2);
    }
    let cmd = positional[0].as_str();
    match cmd {
        "lex" | "parse" | "check" => {
            if positional.len() < 2 {
                eprintln!("hata: `cantle {}` için bir dosya yolu gerekli", cmd);
                eprintln!("kullanım için `cantle --help` yazın");
                return ExitCode::from(2);
            }
            if positional.len() > 2 {
                eprintln!("hata: `cantle {}` tek seferde tek dosya alır", cmd);
                return ExitCode::from(2);
            }
            let file = &positional[1];
            let src = match read_source(file) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("hata: `{}` okunamadı: {}", file, e);
                    return ExitCode::from(2);
                }
            };
            let display = if file == "-" { "<stdin>".to_string() } else { file.clone() };
            match cmd {
                "lex" => cmd_lex(&src, &display, json),
                "parse" => cmd_parse(&src, &display, json),
                _ => cmd_check(&src, &display, json),
            }
        }
        other => {
            eprintln!("hata: bilinmeyen komut `{}`", other);
            eprintln!("komutlar: lex, parse, check, help, version");
            ExitCode::from(2)
        }
    }
}

fn surum_satiri() -> String {
    format!(
        "cantle {} — Cantle derleyici iskeleti (sözlük + ayrıştırma; anlam çözümlemesi henüz yok)",
        SURUM
    )
}

fn yardim_metni() -> String {
    format!(
        "\
cantle {surum} — Cantle derleyici iskeleti

KULLANIM
    cantle <komut> [--json] <dosya>

KOMUTLAR
    lex <dosya>      Kaynağı belirteçlere ayırır ve belirteçleri listeler
    parse <dosya>    Kaynağı ayrıştırır ve sözdizimi ağacını döker
    check <dosya>    Sözlüksel ve sözdizimsel tanıları raporlar (0.1: anlam
                     çözümlemesi ve tür denetimi henüz yok)
    help             Bu yardım metnini yazdırır
    version          Sürüm bilgisini yazdırır

SEÇENEKLER
    --json           Çıktıyı tek bir JSON belgesi olarak stdout'a yazar
    -h, --help       Yardımı yazdırır
    -V, --version    Sürümü yazdırır

DOSYA
    Bir yol ya da standart girdi için `-`

ÇIKIŞ KODLARI
    0   başarılı, hata tanısı yok
    1   kaynakta hata tanısı bulundu
    2   kullanım hatası ya da dosya okunamadı

ÖRNEKLER
    cantle check examples/merhaba.cnt
    cantle parse --json examples/tur.cnt
    cantle lex examples/merhaba.cnt
",
        surum = SURUM
    )
}

fn read_source(file: &str) -> Result<String, String> {
    if file == "-" {
        let mut s = String::new();
        std::io::stdin()
            .read_to_string(&mut s)
            .map_err(|e| e.to_string())?;
        Ok(s)
    } else {
        std::fs::read_to_string(file).map_err(|e| e.to_string())
    }
}

/// Belirteç metnini tek satırda gösterilecek biçime getirir.
fn goster(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    let max = 48;
    if out.chars().count() > max {
        let mut k: String = out.chars().take(max).collect();
        k.push('…');
        k
    } else {
        out
    }
}

fn cmd_lex(src: &str, file: &str, json: bool) -> ExitCode {
    let r = lex(src);
    let index = LineIndex::new(src);
    let renderer = Renderer::new(file, src);
    let has_error = r.diagnostics.iter().any(|d| d.is_error());
    if json {
        let mut out = String::new();
        out.push_str("{\"dosya\":");
        out.push_str(&json_string(file));
        out.push_str(",\"belirteçler\":[");
        for (i, t) in r.tokens.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let (line, col) = index.line_col(src, t.span.start);
            out.push_str(&format!(
                "{{\"tur\":{},\"metin\":{},\"baş\":{},\"son\":{},\"satır\":{},\"sütun\":{}}}",
                json_string(t.kind.name()),
                json_string(t.text(src)),
                t.span.start,
                t.span.end,
                line,
                col
            ));
        }
        out.push_str("],\"tanılar\":");
        out.push_str(&renderer.render_json_all(&r.diagnostics));
        out.push('}');
        println!("{}", out);
    } else {
        let mut stdout = std::io::stdout().lock();
        for t in &r.tokens {
            let (line, col) = index.line_col(src, t.span.start);
            let _ = writeln!(
                stdout,
                "{:>4}:{:<3} {:<12} {}",
                line,
                col,
                t.kind.name(),
                goster(t.text(src))
            );
        }
        let _ = stdout.flush();
        if !r.diagnostics.is_empty() {
            eprint!("{}", renderer.render_all(&r.diagnostics));
        }
    }
    if has_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn cmd_parse(src: &str, file: &str, json: bool) -> ExitCode {
    let r = parse(src, file);
    let renderer = Renderer::new(file, src);
    let has_error = r.diagnostics.iter().any(|d| d.is_error());
    if json {
        let mut out = String::new();
        out.push_str("{\"dosya\":");
        out.push_str(&json_string(file));
        out.push_str(",\"ağaç\":");
        out.push_str(&r.tree.dump_json(src));
        out.push_str(",\"tanılar\":");
        out.push_str(&renderer.render_json_all(&r.diagnostics));
        out.push('}');
        println!("{}", out);
    } else {
        println!("{}", r.tree.dump(src));
        if !r.diagnostics.is_empty() {
            eprint!("{}", renderer.render_all(&r.diagnostics));
        }
    }
    if has_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn cmd_check(src: &str, file: &str, json: bool) -> ExitCode {
    let r = parse(src, file);
    let renderer = Renderer::new(file, src);
    let errors = r.diagnostics.iter().filter(|d| d.is_error()).count();
    let warnings = r.diagnostics.len() - errors;
    if json {
        let mut out = String::new();
        out.push_str("{\"dosya\":");
        out.push_str(&json_string(file));
        out.push_str(",\"tanılar\":");
        out.push_str(&renderer.render_json_all(&r.diagnostics));
        out.push_str(&format!(",\"hata\":{},\"uyarı\":{}}}", errors, warnings));
        println!("{}", out);
    } else {
        if !r.diagnostics.is_empty() {
            eprint!("{}", renderer.render_all(&r.diagnostics));
        }
        if errors == 0 && warnings == 0 {
            println!("{}: hata yok", file);
        } else if errors == 0 {
            println!("{}: hata yok ({} uyarı)", file, warnings);
        } else if warnings == 0 {
            println!("{}: {} hata", file, errors);
        } else {
            println!("{}: {} hata, {} uyarı", file, errors, warnings);
        }
    }
    if errors > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
