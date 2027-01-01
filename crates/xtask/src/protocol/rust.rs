//! Writes `crates/solene-engine/src/protocol.rs`.

use super::NOTE;
use super::schema::{Field, IDS, Item, Kind, Payload, Schema, Type, Variant, is_view};
use std::io::Write;
use std::process::{Command, Stdio};

pub fn render(schema: &Schema) -> Result<String, String> {
    let mut out = String::from(NOTE);
    out.push_str("#![allow(clippy::clone_on_copy)]\n\n");
    out.push_str("use crate::memory_handle::OwnedFd;\nuse crate::wire::{DecodeError, Reader, Wire};\nuse solene_core::{");
    for (_, id) in IDS {
        out.push_str(&format!("{id}, "));
    }
    out.push_str("};\n\n");
    out.push_str(&format!(
        "/// Changes with the schema. The bridge refuses to start when its hash differs.\n\
         pub const PROTOCOL_HASH: u64 = {:#018x};\n\n",
        schema.hash()
    ));
    for item in &schema.items {
        render_item(schema, item, &mut out);
    }
    render_message(schema, "EngineCommand", &schema.commands, true, &mut out);
    render_message(schema, "EngineEvent", &schema.events, false, &mut out);
    rustfmt(&out)
}

fn rustfmt(text: &str) -> Result<String, String> {
    let failed = |error: std::io::Error| format!("cannot run rustfmt: {error}");
    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    // rustfmt reads everything before it writes, so this cannot block on its output.
    child
        .stdin
        .take()
        .ok_or("rustfmt has no stdin")?
        .write_all(text.as_bytes())
        .map_err(failed)?;
    let output = child.wait_with_output().map_err(failed)?;
    if !output.status.success() {
        return Err("rustfmt rejected the generated Rust code".to_string());
    }
    String::from_utf8(output.stdout).map_err(|error| format!("rustfmt output: {error}"))
}

fn docs(lines: &[String], out: &mut String) {
    for line in lines {
        out.push_str(&format!("/// {line}\n"));
    }
}

fn rust_type(ty: &Type) -> String {
    match ty {
        Type::Bool => "bool".into(),
        Type::Number(name) => (*name).into(),
        Type::Id(index) => IDS[*index].1.into(),
        Type::Str => "String".into(),
        Type::Bytes | Type::Pixels => "Vec<u8>".into(),
        Type::Fds => "Vec<OwnedFd>".into(),
        Type::Opt(inner) => format!("Option<{}>", rust_type(inner)),
        Type::List(inner) => format!("Vec<{}>", rust_type(inner)),
        Type::Result(ok, error) => format!("Result<{}, {}>", rust_type(ok), rust_type(error)),
        Type::Tuple(items) => {
            let items: Vec<_> = items.iter().map(rust_type).collect();
            format!("({})", items.join(", "))
        }
        Type::Named(name) => name.clone(),
    }
}

/// Sent beside the message, see `Schema` types `pixels` and `fds`.
fn attached(ty: &Type) -> bool {
    matches!(ty, Type::Pixels | Type::Fds)
}

fn derives(schema: &Schema, payloads: &[&Payload], copy: bool, default: bool) -> String {
    let any = |test: &dyn Fn(&Type) -> bool| {
        payloads
            .iter()
            .any(|payload| schema.payload_contains(payload, test))
    };
    let mut list = vec!["Debug"];
    if !any(&|ty| *ty == Type::Fds) {
        list.push("Clone");
        if copy {
            list.push("Copy");
        }
        list.push("PartialEq");
        if !any(&|ty| matches!(ty, Type::Number("f32" | "f64"))) {
            list.push("Eq");
        }
    }
    if default {
        list.push("Default");
    }
    format!("#[derive({})]\n", list.join(", "))
}

fn declare_fields(fields: &[Field], visibility: &str, out: &mut String) {
    for field in fields.iter().filter(|field| !field.bridge_only) {
        docs(&field.docs, out);
        out.push_str(&format!(
            "{visibility}{}: {},\n",
            field.name,
            rust_type(&field.ty)
        ));
    }
}

fn declare_variants(variants: &[Variant], default: Option<&str>, out: &mut String) {
    for variant in variants {
        docs(&variant.docs, out);
        if default == Some(&variant.name) {
            out.push_str("#[default]\n");
        }
        out.push_str(&variant.name);
        match &variant.payload {
            Payload::Unit => {}
            Payload::Wrap(ty) => out.push_str(&format!("({})", rust_type(ty))),
            Payload::Fields(fields) => {
                out.push_str(" {\n");
                declare_fields(fields, "", out);
                out.push('}');
            }
        }
        out.push_str(",\n");
    }
}

/// Encodes the fields in order; `prefix` is `self.` or empty for pattern bindings.
fn encode_fields(fields: &[Field], prefix: &str, out: &mut String) {
    for field in fields.iter().filter(|field| !attached(&field.ty)) {
        if field.bridge_only {
            let ty = rust_type(&field.ty);
            out.push_str(&format!("<{ty} as Default>::default().encode(out);\n"));
        } else {
            out.push_str(&format!("{prefix}{}.encode(out);\n", field.name));
        }
    }
}

/// `{ name: value, .. }` for a struct expression, read in wire order.
fn decode_fields(fields: &[Field], out: &mut String) {
    // Skipped fields need a statement, so read everything into locals first.
    for field in fields {
        let (name, ty) = (&field.name, rust_type(&field.ty));
        if attached(&field.ty) {
            out.push_str(&format!("let {name} = Vec::new();\n"));
        } else if field.bridge_only {
            out.push_str(&format!("<{ty} as Wire>::skip(reader)?;\n"));
        } else {
            out.push_str(&format!("let {name} = Wire::decode(reader)?;\n"));
        }
    }
}

fn names(fields: &[Field]) -> String {
    let names: Vec<_> = fields
        .iter()
        .filter(|field| !field.bridge_only)
        .map(|field| field.name.as_str())
        .collect();
    names.join(", ")
}

fn encode_variants(variants: &[Variant], tag: &str, out: &mut String) {
    out.push_str("match self {\n");
    for (index, variant) in variants.iter().enumerate() {
        let name = &variant.name;
        let write_tag = format!("{index}{tag}.encode(out)");
        match &variant.payload {
            Payload::Unit => out.push_str(&format!("Self::{name} => {write_tag},\n")),
            Payload::Wrap(_) => out.push_str(&format!(
                "Self::{name}(value) => {{ {write_tag}; value.encode(out); }}\n"
            )),
            Payload::Fields(fields) => {
                let bound: Vec<_> = fields
                    .iter()
                    .filter(|field| !field.bridge_only)
                    .map(|field| {
                        if attached(&field.ty) {
                            format!("{}: _", field.name)
                        } else {
                            field.name.clone()
                        }
                    })
                    .collect();
                out.push_str(&format!(
                    "Self::{name} {{ {} }} => {{ {write_tag};\n",
                    bound.join(", ")
                ));
                encode_fields(fields, "", out);
                out.push_str("}\n");
            }
        }
    }
    out.push_str("}\n");
}

fn decode_variants(owner: &str, variants: &[Variant], tag: &str, out: &mut String) {
    out.push_str(&format!("Ok(match {tag}::decode(reader)? {{\n"));
    for (index, variant) in variants.iter().enumerate() {
        let name = &variant.name;
        match &variant.payload {
            Payload::Unit => out.push_str(&format!("{index} => Self::{name},\n")),
            Payload::Wrap(_) => out.push_str(&format!(
                "{index} => Self::{name}(Wire::decode(reader)?),\n"
            )),
            Payload::Fields(fields) => {
                out.push_str(&format!("{index} => {{\n"));
                decode_fields(fields, out);
                out.push_str(&format!("Self::{name} {{ {} }}\n}}\n", names(fields)));
            }
        }
    }
    out.push_str(&format!(
        "tag => return Err(DecodeError::UnknownTag {{ what: \"{owner}\", tag: tag.into() }}),\n}})\n"
    ));
}

fn render_item(schema: &Schema, item: &Item, out: &mut String) {
    let name = &item.name;
    docs(&item.docs, out);
    let (mut encode, mut decode, mut min_size) = (String::new(), String::new(), "1".to_string());
    match &item.kind {
        Kind::Enum { choices, default } => {
            out.push_str(&derives(schema, &[], true, default.is_some()));
            out.push_str(&format!("pub enum {name} {{\n"));
            declare_variants(choices, default.as_deref(), out);
            out.push_str("}\n\n");
            encode.push_str("(*self as u8).encode(out);\n");
            decode_variants(name, choices, "u8", &mut decode);
        }
        Kind::Union(variants) => {
            let payloads: Vec<_> = variants.iter().map(|variant| &variant.payload).collect();
            out.push_str(&derives(schema, &payloads, false, false));
            out.push_str(&format!("pub enum {name} {{\n"));
            declare_variants(variants, None, out);
            out.push_str("}\n\n");
            encode_variants(variants, "u8", &mut encode);
            decode_variants(name, variants, "u8", &mut decode);
        }
        Kind::Struct {
            fields,
            copy,
            default,
        } => {
            let payload = Payload::Fields(fields.clone());
            out.push_str(&derives(schema, &[&payload], *copy, *default));
            out.push_str(&format!("pub struct {name} {{\n"));
            declare_fields(fields, "pub ", out);
            out.push_str("}\n\n");
            encode_fields(fields, "self.", &mut encode);
            decode_fields(fields, &mut decode);
            decode.push_str(&format!("Ok(Self {{ {} }})\n", names(fields)));
            let sizes: Vec<_> = fields
                .iter()
                .filter(|field| !attached(&field.ty))
                .map(|field| format!("<{} as Wire>::MIN_SIZE", rust_type(&field.ty)))
                .collect();
            min_size = sizes.join(" + ");
        }
        Kind::Flags(flags) => {
            out.push_str(&derives(schema, &[], true, true));
            out.push_str(&format!("pub struct {name} {{\n"));
            declare_fields(flags, "pub ", out);
            out.push_str(&format!(
                "}}\n\nimpl {name} {{\npub const fn bits(self) -> u32 {{\n"
            ));
            let bits: Vec<_> = flags
                .iter()
                .enumerate()
                .map(|(index, flag)| match index {
                    0 => format!("self.{} as u32", flag.name),
                    _ => format!("(self.{} as u32) << {index}", flag.name),
                })
                .collect();
            out.push_str(&format!("{}\n}}\n\n", bits.join(" | ")));
            out.push_str("/// `None` when a bit outside the known flags is set.\n");
            out.push_str("pub const fn from_bits(bits: u32) -> Option<Self> {\n");
            out.push_str(&format!(
                "if bits >> {} != 0 {{ return None; }}\nSome(Self {{\n",
                flags.len()
            ));
            for (index, flag) in flags.iter().enumerate() {
                out.push_str(&format!("{}: bits & {} != 0,\n", flag.name, 1 << index));
            }
            out.push_str("})\n}\n}\n\n");
            encode.push_str("(self.bits() as u8).encode(out);\n");
            decode.push_str(&format!(
                "let bits = u32::from(u8::decode(reader)?);\n\
                 Self::from_bits(bits).ok_or(DecodeError::UnknownTag {{ what: \"{name}\", tag: bits }})\n"
            ));
        }
    }
    out.push_str(&format!(
        "impl Wire for {name} {{\nconst MIN_SIZE: usize = {min_size};\n\n\
         fn encode(&self, out: &mut Vec<u8>) {{\n{encode}}}\n\n\
         fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {{\n{decode}}}\n}}\n\n"
    ));
}

/// A `match` over all variants that answers with an optional ID.
fn accessor(
    variants: &[Variant],
    answer: impl Fn(&Variant) -> Option<(String, String)>,
    out: &mut String,
) {
    out.push_str("match self {\n");
    let answers: Vec<_> = variants
        .iter()
        .filter_map(|variant| answer(variant).map(|answer| (variant, answer)))
        .collect();
    let mut bodies: Vec<&(String, String)> = Vec::new();
    for (variant, answer) in &answers {
        if let Payload::Wrap(_) = variant.payload {
            // Every variant wraps another type, so these cannot share an arm.
            out.push_str(&format!("Self::{}(value) => {},\n", variant.name, answer.1));
        } else if !bodies.contains(&answer) {
            bodies.push(answer);
        }
    }
    for body in bodies {
        let patterns: Vec<_> = answers
            .iter()
            .filter(|(_, answer)| answer == body)
            .map(|(variant, _)| format!("Self::{} {{ {}, .. }}", variant.name, body.0))
            .collect();
        out.push_str(&format!("{} => {},\n", patterns.join(" | "), body.1));
    }
    if answers.len() < variants.len() {
        out.push_str("_ => None,\n");
    }
    out.push_str("}\n");
}

fn about_view(schema: &Schema, variant: &Variant) -> Option<(String, String)> {
    let find = |fields: &[Field]| -> Option<(String, bool)> {
        let visible = || {
            fields
                .iter()
                .filter(|field| !field.bridge_only && is_view(&field.ty))
        };
        visible()
            .find(|field| field.name == "view_id")
            .or_else(|| visible().find(|field| field.about))
            .map(|field| (field.name.clone(), matches!(field.ty, Type::Opt(_))))
    };
    match &variant.payload {
        Payload::Unit => None,
        Payload::Fields(fields) => {
            let (name, optional) = find(fields)?;
            let body = if optional {
                format!("*{name}")
            } else {
                format!("Some(*{name})")
            };
            Some((name, body))
        }
        Payload::Wrap(Type::Named(name)) => {
            let item = schema.items.iter().find(|item| item.name == *name)?;
            let Kind::Struct { fields, .. } = &item.kind else {
                return None;
            };
            let (name, optional) = find(fields)?;
            let body = if optional {
                format!("value.{name}")
            } else {
                format!("Some(value.{name})")
            };
            Some(("value".to_string(), body))
        }
        Payload::Wrap(_) => None,
    }
}

fn about_request(variant: &Variant) -> Option<(String, String)> {
    let Payload::Fields(fields) = &variant.payload else {
        return None;
    };
    fields
        .iter()
        .any(|field| field.name == "request_id" && field.ty == Type::Id(1))
        .then(|| ("request_id".to_string(), "Some(*request_id)".to_string()))
}

fn render_message(
    schema: &Schema,
    name: &str,
    variants: &[Variant],
    command: bool,
    out: &mut String,
) {
    let payloads: Vec<_> = variants.iter().map(|variant| &variant.payload).collect();
    out.push_str(&derives(schema, &payloads, false, false));
    out.push_str(&format!("pub enum {name} {{\n"));
    declare_variants(variants, None, out);
    out.push_str(&format!("}}\n\nimpl {name} {{\n"));

    out.push_str(if command {
        "/// The view this command is for. `None` when it targets no existing view.\n"
    } else {
        "/// The view this event is about; for a popup the view that opened it.\n"
    });
    out.push_str("pub fn view_id(&self) -> Option<ViewId> {\n");
    accessor(variants, |variant| about_view(schema, variant), out);
    out.push_str("}\n\n");
    out.push_str(if command {
        "/// The ID its reply will carry.\n"
    } else {
        "/// The command this event answers.\n"
    });
    out.push_str("pub fn request_id(&self) -> Option<RequestId> {\n");
    accessor(variants, about_request, out);
    out.push_str("}\n\n");

    if !command {
        out.push_str(
            "/// A copy, or `None` for an event that carries pixels or file descriptors.\n\
             pub fn try_clone(&self) -> Option<Self> {\nSome(match self {\n",
        );
        for variant in variants {
            let name = &variant.name;
            if schema.payload_contains(&variant.payload, &attached) {
                out.push_str(&format!("Self::{name} {{ .. }} => return None,\n"));
                continue;
            }
            match &variant.payload {
                Payload::Unit => out.push_str(&format!("Self::{name} => Self::{name},\n")),
                Payload::Wrap(_) => out.push_str(&format!(
                    "Self::{name}(value) => Self::{name}(value.clone()),\n"
                )),
                Payload::Fields(fields) => {
                    let copies: Vec<_> = fields
                        .iter()
                        .filter(|field| !field.bridge_only)
                        .map(|field| format!("{0}: {0}.clone()", field.name))
                        .collect();
                    out.push_str(&format!(
                        "Self::{name} {{ {} }} => Self::{name} {{ {} }},\n",
                        names(fields),
                        copies.join(", ")
                    ));
                }
            }
        }
        out.push_str("})\n}\n\n");
    }

    out.push_str(
        "/// Appends the wire form to `out`.\npub fn encode(&self, out: &mut Vec<u8>) {\n",
    );
    encode_variants(variants, "u16", out);
    out.push_str(
        "}\n\n/// Reads one whole message.\n\
         pub fn decode(message: &[u8]) -> Result<Self, DecodeError> {\n\
         let mut reader = Reader::new(message);\n\
         let value = Self::decode_from(&mut reader)?;\n\
         reader.finish()?;\nOk(value)\n}\n\n\
         fn decode_from(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {\n",
    );
    decode_variants(name, variants, "u16", out);
    out.push_str("}\n}\n\n");
}
