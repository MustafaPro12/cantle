//! Type system and memory layout for the native Cantle backend.
//!
//! The native subset is statically typed: every value has a [`Type`] with a
//! fixed size and alignment for the chosen target. Scalar types fit in one
//! machine word and travel in registers; `Float`, structs, enums and arrays are
//! *by-reference* values — an expression of such a type evaluates to the
//! address of its storage, which lives in the function's stack frame or in a
//! global.

use std::collections::HashMap;

use crate::Pos;

/// A type of the native subset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    /// `()` — a function that returns nothing.
    Unit,
    /// The type of an expression that never produces a value (`return`, `break`,
    /// `continue`, or a block that ends with one of them).
    Never,
    /// `Bool` — one byte in memory, 0 or 1.
    Bool,
    /// `Int` — the signed target word: 64 bits on `x86_64-linux`, 32 bits on
    /// `i686-unknown-none`.
    Int,
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    /// `usize` — the unsigned target word.
    Usize,
    /// `isize` — the signed target word.
    Isize,
    /// `Char` — a 32-bit Unicode scalar value.
    Char,
    /// `Float` — an IEEE-754 double (8 bytes).
    Float,
    /// `String` — a pointer to NUL-terminated UTF-8 bytes.
    String,
    /// A type name that has not been resolved yet (`List<Int>`, `Point`, ...).
    Named(String),
    /// A declared `struct`.
    Struct(String),
    /// A declared `enum`.
    Enum(String),
    /// `*T` / `*mut T` — a raw pointer to `T`.
    Ptr(Box<Type>, bool),
    /// The address of a function (`&name`).
    Fn,
    /// `[T; N]` / `Array<T, N>` — a fixed-size array.
    Array(Box<Type>, usize),
}

impl Type {
    /// Human-readable name used in diagnostics.
    pub fn display(&self) -> String {
        match self {
            Type::Unit => "()".to_string(),
            Type::Never => "Never".to_string(),
            Type::Bool => "Bool".to_string(),
            Type::Int => "Int".to_string(),
            Type::I8 => "i8".to_string(),
            Type::I16 => "i16".to_string(),
            Type::I32 => "i32".to_string(),
            Type::I64 => "i64".to_string(),
            Type::U8 => "u8".to_string(),
            Type::U16 => "u16".to_string(),
            Type::U32 => "u32".to_string(),
            Type::U64 => "u64".to_string(),
            Type::Usize => "usize".to_string(),
            Type::Isize => "isize".to_string(),
            Type::Char => "Char".to_string(),
            Type::Float => "Float".to_string(),
            Type::String => "String".to_string(),
            Type::Named(n) | Type::Struct(n) | Type::Enum(n) => n.clone(),
            Type::Ptr(inner, _) => format!("*{}", inner.display()),
            Type::Fn => "fn".to_string(),
            Type::Array(elem, n) => format!("[{}; {}]", elem.display(), n),
        }
    }

    /// True when values of this type are represented by the address of their
    /// storage instead of a word in `%rax`.
    pub fn is_by_ref(&self) -> bool {
        matches!(self, Type::Float | Type::Struct(_) | Type::Enum(_) | Type::Array(_, _))
    }

    /// True for the integer types (signed and unsigned).
    pub fn is_int(&self) -> bool {
        matches!(
            self,
            Type::Int
                | Type::I8
                | Type::I16
                | Type::I32
                | Type::I64
                | Type::U8
                | Type::U16
                | Type::U32
                | Type::U64
                | Type::Usize
                | Type::Isize
                | Type::Char
        )
    }

    /// True when the integer type is unsigned (or `Char`).
    pub fn is_unsigned(&self) -> bool {
        matches!(self, Type::U8 | Type::U16 | Type::U32 | Type::U64 | Type::Usize | Type::Char)
    }

    /// True for types that fit in one machine word and travel in `%rax`.
    pub fn is_word(&self) -> bool {
        matches!(self, Type::Bool | Type::String | Type::Ptr(_, _) | Type::Fn) || self.is_int()
    }

    /// True when this is a signed integer type.
    pub fn is_signed_int(&self) -> bool {
        self.is_int() && !self.is_unsigned()
    }
}

/// A `struct` declaration: its name and its fields in source order.
#[derive(Debug, Clone)]
pub struct StructDecl {
    pub name: String,
    pub fields: Vec<(String, Type)>,
    pub pos: Pos,
}

/// An `enum` declaration: its name and its variants.
#[derive(Debug, Clone)]
pub struct EnumDecl {
    pub name: String,
    pub variants: Vec<VariantDecl>,
    pub pos: Pos,
}

/// One variant of an enum, with its payload fields.
#[derive(Debug, Clone)]
pub struct VariantDecl {
    pub name: String,
    pub fields: Vec<(String, Type)>,
    pub pos: Pos,
}

/// A field of a struct or a variant payload.
#[derive(Debug, Clone)]
pub struct FieldInfo {
    pub name: String,
    pub ty: Type,
    /// Byte offset from the start of the enclosing struct / payload area.
    pub offset: usize,
}

/// Layout of a declared struct.
#[derive(Debug, Clone)]
pub struct StructInfo {
    pub name: String,
    pub fields: Vec<FieldInfo>,
    pub size: usize,
    pub align: usize,
}

/// Layout of one enum variant.
#[derive(Debug, Clone)]
pub struct VariantInfo {
    pub name: String,
    pub fields: Vec<FieldInfo>,
    pub payload_size: usize,
    pub tag: usize,
}

/// Layout of a declared enum: a word-sized tag followed by the union of the
/// variant payloads.
#[derive(Debug, Clone)]
pub struct EnumInfo {
    pub name: String,
    pub variants: Vec<VariantInfo>,
    /// Offset at which the payload area starts (after the tag, aligned).
    pub payload_start: usize,
    pub size: usize,
    pub align: usize,
}

/// All declared structs and enums of a program, with layouts for one target.
#[derive(Debug, Clone)]
pub struct TypeTable {
    pub word: usize,
    pub structs: HashMap<String, StructInfo>,
    pub enums: HashMap<String, EnumInfo>,
}

/// Rounds `v` up to a multiple of `a` (a power of two, at least 1).
pub fn align_up(v: usize, a: usize) -> usize {
    let a = a.max(1);
    (v + a - 1) / a * a
}

impl TypeTable {
    /// Builds the table from the declarations of a program.
    pub fn build(word: usize, structs: &[StructDecl], enums: &[EnumDecl]) -> Result<TypeTable, String> {
        let mut table = TypeTable { word, structs: HashMap::new(), enums: HashMap::new() };
        for s in structs {
            if table.structs.contains_key(&s.name) || table.enums.contains_key(&s.name) {
                return Err(format!("type `{}` is defined more than once", s.name));
            }
            table.structs.insert(s.name.clone(), StructInfo { name: s.name.clone(), fields: Vec::new(), size: 0, align: 1 });
        }
        for e in enums {
            if table.structs.contains_key(&e.name) || table.enums.contains_key(&e.name) {
                return Err(format!("type `{}` is defined more than once", e.name));
            }
            table.enums.insert(e.name.clone(), EnumInfo { name: e.name.clone(), variants: Vec::new(), payload_start: word, size: word, align: word });
        }
        // Resolve field types (names may refer to declarations further down).
        let mut resolved_structs: HashMap<String, Vec<FieldInfo>> = HashMap::new();
        for s in structs {
            let mut fields = Vec::new();
            let mut seen: Vec<String> = Vec::new();
            for (name, ty) in &s.fields {
                if seen.contains(name) {
                    return Err(format!("struct `{}` has two fields named `{}`", s.name, name));
                }
                seen.push(name.clone());
                let ty = table.resolve(ty).map_err(|e| format!("struct `{}`: {}", s.name, e))?;
                fields.push(FieldInfo { name: name.clone(), ty, offset: 0 });
            }
            resolved_structs.insert(s.name.clone(), fields);
        }
        let mut resolved_enums: HashMap<String, Vec<(String, Vec<FieldInfo>)>> = HashMap::new();
        for e in enums {
            let mut variants = Vec::new();
            let mut seen: Vec<String> = Vec::new();
            for v in &e.variants {
                if seen.contains(&v.name) {
                    return Err(format!("enum `{}` has two variants named `{}`", e.name, v.name));
                }
                seen.push(v.name.clone());
                let mut fields = Vec::new();
                let mut fseen: Vec<String> = Vec::new();
                for (name, ty) in &v.fields {
                    if fseen.contains(name) {
                        return Err(format!("variant `{}::{}` has two fields named `{}`", e.name, v.name, name));
                    }
                    fseen.push(name.clone());
                    let ty = table.resolve(ty).map_err(|err| format!("variant `{}::{}`: {}", e.name, v.name, err))?;
                    fields.push(FieldInfo { name: name.clone(), ty, offset: 0 });
                }
                variants.push((v.name.clone(), fields));
            }
            resolved_enums.insert(e.name.clone(), variants);
        }
        // Lay out structs and enums; a cycle in the layout is a recursive type.
        for s in structs {
            let fields = resolved_structs.get(&s.name).cloned().unwrap_or_default();
            let mut info = StructInfo { name: s.name.clone(), fields, size: 0, align: 1 };
            table.layout_struct(&mut info, &resolved_structs, &resolved_enums, &mut Vec::new())
                .map_err(|e| format!("struct `{}`: {}", s.name, e))?;
            table.structs.insert(s.name.clone(), info);
        }
        for e in enums {
            let variants = resolved_enums.get(&e.name).cloned().unwrap_or_default();
            let mut infos = Vec::new();
            for (name, fields) in variants {
                infos.push((name, fields));
            }
            let info = table.layout_enum(&e.name, infos, &resolved_structs, &resolved_enums, &mut Vec::new())
                .map_err(|err| format!("enum `{}`: {}", e.name, err))?;
            table.enums.insert(e.name.clone(), info);
        }
        Ok(table)
    }

    /// Lays out one struct, computing nested struct sizes on demand.
    fn layout_struct(
        &self,
        info: &mut StructInfo,
        pending_structs: &HashMap<String, Vec<FieldInfo>>,
        pending_enums: &HashMap<String, Vec<(String, Vec<FieldInfo>)>>,
        visiting: &mut Vec<String>,
    ) -> Result<(), String> {
        let name = info.name.clone();
        if visiting.contains(&name) {
            return Err(format!("contains itself (`{}`); store a `*{}` pointer instead of the value", name, name));
        }
        visiting.push(name.clone());
        let mut offset = 0usize;
        let mut max_align = 1usize;
        let mut fields = info.fields.clone();
        for f in fields.iter_mut() {
            let (size, align) = self.size_align_pending(&f.ty, pending_structs, pending_enums, visiting)?;
            offset = align_up(offset, align);
            f.offset = offset;
            offset += size;
            max_align = max_align.max(align);
        }
        visiting.pop();
        info.fields = fields;
        info.align = max_align;
        info.size = align_up(offset, max_align).max(1);
        Ok(())
    }

    fn layout_enum(
        &self,
        name: &str,
        variants: Vec<(String, Vec<FieldInfo>)>,
        pending_structs: &HashMap<String, Vec<FieldInfo>>,
        pending_enums: &HashMap<String, Vec<(String, Vec<FieldInfo>)>>,
        visiting: &mut Vec<String>,
    ) -> Result<EnumInfo, String> {
        if visiting.iter().any(|v| v == name) {
            return Err(format!("contains itself (`{}`); store a `*{}` pointer instead of the value", name, name));
        }
        visiting.push(name.to_string());
        let mut infos = Vec::new();
        let mut payload_align = self.word;
        let mut payload_size = 0usize;
        for (tag, (vname, fields)) in variants.into_iter().enumerate() {
            let mut offset = 0usize;
            let mut max_align = 1usize;
            let mut out = Vec::new();
            for mut f in fields {
                let (size, align) = self.size_align_pending(&f.ty, pending_structs, pending_enums, visiting)?;
                offset = align_up(offset, align);
                f.offset = offset;
                offset += size;
                max_align = max_align.max(align);
                out.push(f);
            }
            payload_align = payload_align.max(max_align);
            payload_size = payload_size.max(align_up(offset, max_align));
            infos.push(VariantInfo { name: vname, fields: out, payload_size: align_up(offset, max_align), tag });
        }
        visiting.pop();
        let payload_start = align_up(self.word, payload_align);
        let align = payload_align.max(self.word);
        let size = align_up(payload_start + payload_size, align).max(self.word);
        Ok(EnumInfo { name: name.to_string(), variants: infos, payload_start, size, align })
    }

    fn size_align_pending(
        &self,
        ty: &Type,
        pending_structs: &HashMap<String, Vec<FieldInfo>>,
        pending_enums: &HashMap<String, Vec<(String, Vec<FieldInfo>)>>,
        visiting: &mut Vec<String>,
    ) -> Result<(usize, usize), String> {
        match ty {
            Type::Struct(name) | Type::Named(name) if pending_structs.contains_key(name) => {
                if visiting.contains(name) {
                    return Err(format!("contains itself (`{}`); store a `*{}` pointer instead of the value", name, name));
                }
                let fields = pending_structs[name].clone();
                let mut tmp = StructInfo { name: name.clone(), fields, size: 0, align: 1 };
                self.layout_struct(&mut tmp, pending_structs, pending_enums, visiting)?;
                Ok((tmp.size, tmp.align))
            }
            Type::Enum(name) | Type::Named(name) if pending_enums.contains_key(name) => {
                if visiting.iter().any(|v| v == name) {
                    return Err(format!("contains itself (`{}`); store a `*{}` pointer instead of the value", name, name));
                }
                let variants = pending_enums[name].clone();
                let info = self.layout_enum(name, variants, pending_structs, pending_enums, visiting)?;
                Ok((info.size, info.align))
            }
            _ => self.size_align(ty),
        }
    }

    /// Resolves `Named` types against the declarations; other types are
    /// returned unchanged (with nested types resolved).
    pub fn resolve(&self, ty: &Type) -> Result<Type, String> {
        Ok(match ty {
            Type::Named(name) => {
                if self.structs.contains_key(name) {
                    Type::Struct(name.clone())
                } else if self.enums.contains_key(name) {
                    Type::Enum(name.clone())
                } else {
                    let hint = match name.as_str() {
                        "List" | "Map" | "Set" | "StringBuilder" | "Option" | "Result" => {
                            format!(
                                "`{}` is an interpreter type and is not available in native builds; use a fixed-size array `[T; N]` or a struct",
                                name
                            )
                        }
                        _ => format!(
                            "unknown type `{}`: declare it with `struct` or `enum`, or use a primitive type (Int, Float, Bool, Char, String, u8..u64, i8..i64, usize, isize, *T, [T; N])",
                            name
                        ),
                    };
                    return Err(hint);
                }
            }
            Type::Ptr(inner, m) => Type::Ptr(Box::new(self.resolve(inner)?), *m),
            Type::Array(inner, n) => Type::Array(Box::new(self.resolve(inner)?), *n),
            other => other.clone(),
        })
    }

    /// Size in bytes and alignment of a resolved type.
    pub fn size_align(&self, ty: &Type) -> Result<(usize, usize), String> {
        Ok(match ty {
            Type::Unit | Type::Never => (0, 1),
            Type::Bool => (1, 1),
            Type::I8 | Type::U8 => (1, 1),
            Type::I16 | Type::U16 => (2, 2),
            Type::I32 | Type::U32 | Type::Char => (4, 4),
            Type::Int | Type::Isize | Type::Usize | Type::String | Type::Ptr(_, _) | Type::Fn => {
                (self.word, self.word)
            }
            Type::I64 | Type::U64 => {
                if self.word == 8 {
                    (8, 8)
                } else {
                    return Err(format!("`{}` needs a 64-bit target; on this 32-bit target use `Int` (the 32-bit word) or a pair of words", ty.display()));
                }
            }
            Type::Float => (8, 8),
            Type::Struct(name) | Type::Named(name) => match self.structs.get(name) {
                Some(s) => (s.size, s.align),
                None => return Err(format!("unknown struct type `{}`", name)),
            },
            Type::Enum(name) => match self.enums.get(name) {
                Some(e) => (e.size, e.align),
                None => return Err(format!("unknown enum type `{}`", name)),
            },
            Type::Array(elem, n) => {
                let (es, ea) = self.size_align(elem)?;
                (es * n, ea)
            }
        })
    }

    /// Size in bytes of a resolved type.
    pub fn size_of(&self, ty: &Type) -> Result<usize, String> {
        Ok(self.size_align(ty)?.0)
    }

    /// Alignment in bytes of a resolved type.
    pub fn align_of(&self, ty: &Type) -> Result<usize, String> {
        Ok(self.size_align(ty)?.1)
    }

    /// Size of a stack slot for a local of this type: scalars occupy one word,
    /// by-reference values occupy their packed size (at least one byte).
    pub fn slot_size(&self, ty: &Type) -> usize {
        if ty.is_by_ref() {
            self.size_of(ty).unwrap_or(self.word).max(1)
        } else {
            self.word
        }
    }
}
