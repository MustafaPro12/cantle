//! Cantle 0.1 ayrıştırıcısı.
//!
//! `cantle-parser`, sözlük çözümleyicinin belirteçlerini özyinelemeli inişle
//! betikli bir ağaca ([`ast::Tree`]) dönüştürür. Ayrıştırıcı 0.1 iskeletinde
//! *yalnızca* sözdizimi tanıları üretir (`E00xx`); ileri sürüm yapıları
//! (`actor`, `region`, `par for`, `with`, `async`/`await`, `any`, `impl`
//! sınırları) dilbilgisine göre ayrıştırılır ve tanı üretmez — sürüm
//! denetimleri `cantle check` katmanının işidir.
//!
//! Giriş noktaları:
//! - [`parse`]: tam bir kaynak dosyayı (öğe dizisi) ayrıştırır,
//! - [`parse_fragment`]: deyim dizisini (ör. `fn` gövdesi) ayrıştırır.
//!
//! Dönen [`ParseResult::diagnostics`] sözlüksel tanıları da içerir ve konuma
//! göre sıralıdır.

pub mod ast;
pub mod parser;

pub use ast::{Element, Node, NodeKind, Tree};
pub use parser::{parse, parse_fragment, ParseResult, Parser};
