//! Writes `bridge/src/protocol.h` and `bridge/src/protocol.cpp`.

use super::NOTE;
use super::schema::{Field, Item, Kind, Payload, Rules, Schema, Type, Variant};

const CPP_KEYWORDS: &[&str] = &[
    "auto",
    "bool",
    "case",
    "catch",
    "char",
    "class",
    "concept",
    "default",
    "delete",
    "double",
    "explicit",
    "export",
    "float",
    "friend",
    "goto",
    "inline",
    "int",
    "long",
    "namespace",
    "new",
    "not",
    "operator",
    "or",
    "and",
    "private",
    "protected",
    "public",
    "register",
    "requires",
    "short",
    "signed",
    "sizeof",
    "switch",
    "template",
    "this",
    "throw",
    "typedef",
    "typename",
    "union",
    "unsigned",
    "using",
    "void",
    "volatile",
    "xor",
];

/// Commands or events, each in its own namespace.
struct Group<'a> {
    namespace: &'static str,
    alias: &'static str,
    variants: &'a [Variant],
}

fn groups(schema: &Schema) -> [Group<'_>; 2] {
    [
        Group {
            namespace: "commands",
            alias: "Command",
            variants: &schema.commands,
        },
        Group {
            namespace: "events",
            alias: "Event",
            variants: &schema.events,
        },
    ]
}

fn member(name: &str) -> String {
    if CPP_KEYWORDS.contains(&name) {
        format!("{name}_")
    } else {
        name.to_string()
    }
}

fn cpp_type(ty: &Type) -> String {
    match ty {
        Type::Bool => "bool".into(),
        Type::Number(name) => (*name).into(),
        Type::Id(_) => "u64".into(),
        Type::Str => "String".into(),
        Type::Bytes => "Vector<u8>".into(),
        Type::Pixels | Type::Fds => unreachable!("is sent beside the message"),
        Type::Opt(inner) => format!("Optional<{}>", cpp_type(inner)),
        Type::List(inner) => format!("Vector<{}>", cpp_type(inner)),
        Type::Result(ok, error) => format!("Variant<{}, {}>", cpp_type(ok), cpp_type(error)),
        Type::Tuple(items) => format!("Array<{}, {}>", cpp_type(&items[0]), items.len()),
        Type::Named(name) => format!("protocol::{name}"),
    }
}

/// Fields the message carries; pixels and file descriptors are sent beside it.
fn wire_fields(fields: &[Field]) -> impl Iterator<Item = &Field> {
    fields
        .iter()
        .filter(|field| !matches!(field.ty, Type::Pixels | Type::Fds))
}

fn docs(lines: &[String], indent: &str, out: &mut String) {
    for line in lines {
        out.push_str(&format!("{indent}// {line}\n"));
    }
}

fn declare_fields(fields: &[Field], indent: &str, out: &mut String) {
    for field in wire_fields(fields) {
        docs(&field.docs, indent, out);
        let default = match &field.ty {
            Type::Bool => " { false }".to_string(),
            Type::Number(_) | Type::Id(_) => " { 0 }".to_string(),
            Type::Result(ok, _) => format!(" {{ {} {{}} }}", cpp_type(ok)),
            _ => " {}".to_string(),
        };
        out.push_str(&format!(
            "{indent}{} {}{default};\n",
            cpp_type(&field.ty),
            member(&field.name)
        ));
    }
}

fn declare_case(variant: &Variant, tag: Option<usize>, indent: &str, out: &mut String) {
    docs(&variant.docs, indent, out);
    out.push_str(&format!("{indent}struct {} {{\n", variant.name));
    if let Some(tag) = tag {
        out.push_str(&format!("{indent}    static constexpr u16 TAG = {tag};\n"));
    }
    match &variant.payload {
        Payload::Unit => {}
        Payload::Wrap(ty) => {
            out.push_str(&format!("{indent}    {} value {{}};\n", cpp_type(ty)));
        }
        Payload::Fields(fields) => declare_fields(fields, &format!("{indent}    "), out),
    }
    out.push_str(&format!("{indent}}};\n"));
}

fn declare_item(item: &Item, out: &mut String) {
    let name = &item.name;
    docs(&item.docs, "", out);
    match &item.kind {
        Kind::Enum { choices, .. } => {
            out.push_str(&format!("enum class {name} : u8 {{\n"));
            for choice in choices {
                docs(&choice.docs, "    ", out);
                out.push_str(&format!("    {},\n", choice.name));
            }
            out.push_str("};\n\n");
        }
        Kind::Struct { fields, copy, .. } => {
            out.push_str(&format!("struct {name} {{\n"));
            declare_fields(fields, "    ", out);
            if *copy {
                out.push_str(&format!(
                    "    bool operator==({name} const&) const = default;\n"
                ));
            }
            out.push_str("};\n\n");
        }
        Kind::Union(variants) => {
            out.push_str(&format!("struct {name} {{\n"));
            for variant in variants {
                declare_case(variant, None, "    ", out);
            }
            let names: Vec<_> = variants.iter().map(|v| v.name.as_str()).collect();
            out.push_str(&format!(
                "\n    Variant<{}> value {{ {} {{}} }};\n}};\n\n",
                names.join(", "),
                names[0]
            ));
        }
        Kind::Flags(flags) => {
            out.push_str(&format!("struct {name} {{\n"));
            for (index, flag) in flags.iter().enumerate() {
                docs(&flag.docs, "    ", out);
                out.push_str(&format!(
                    "    static constexpr u8 {} = 1 << {index};\n",
                    flag.name.to_uppercase()
                ));
            }
            out.push_str("    u8 bits { 0 };\n");
            out.push_str(&format!(
                "    bool has(u8 flag) const {{ return (bits & flag) != 0; }}\n    \
                 bool operator==({name} const&) const = default;\n}};\n\n"
            ));
        }
    }
}

pub fn render_header(schema: &Schema) -> String {
    let mut out = String::from(NOTE);
    out.push_str(
        "\n#pragma once\n\n#include <AK/Array.h>\n#include <AK/Error.h>\n#include <AK/Optional.h>\n\
         #include <AK/Span.h>\n#include <AK/String.h>\n#include <AK/Types.h>\n\
         #include <AK/Variant.h>\n#include <AK/Vector.h>\n\nnamespace solene::protocol {\n\n",
    );
    out.push_str(&format!(
        "inline constexpr u64 HASH = {:#018x};\n\n",
        schema.hash()
    ));
    for item in &schema.items {
        declare_item(item, &mut out);
    }
    for group in groups(schema) {
        out.push_str(&format!("namespace {} {{\n\n", group.namespace));
        for (tag, variant) in group.variants.iter().enumerate() {
            declare_case(variant, Some(tag), "", &mut out);
            out.push('\n');
        }
        out.push_str("}\n\n");
        let names: Vec<_> = group
            .variants
            .iter()
            .map(|variant| format!("    {}::{}", group.namespace, variant.name))
            .collect();
        out.push_str(&format!(
            "using {} = Variant<\n{}>;\n\n",
            group.alias,
            names.join(",\n")
        ));
    }
    out.push_str(
        "// Reads one whole message. Unknown tags, invalid UTF-8, bytes left over and broken field\n\
         // rules are errors.\n\
         ErrorOr<Command> decode_command(ReadonlyBytes);\nErrorOr<Event> decode_event(ReadonlyBytes);\n\n\
         // Appends the wire form of a command or an event.\n\
         template<typename Message>\nvoid encode(Vector<u8>&, Message const&);\n\n}\n",
    );
    for group in groups(schema) {
        let names: Vec<_> = group
            .variants
            .iter()
            .map(|variant| format!("    M({})", variant.name))
            .collect();
        out.push_str(&format!(
            "\n#define SOLENE_FOR_EACH_{}(M) \\\n{}\n",
            group.alias.to_uppercase(),
            names.join(" \\\n")
        ));
    }
    out
}

/// The extra statement that rejects a value breaking the field's rules.
fn rule_check(field: &Field) -> String {
    let Rules {
        nonzero,
        nonempty,
        no_nul,
        absolute,
        max,
    } = &field.rules;
    let value = format!("value.{}", member(&field.name));
    let mut out = String::new();
    if *nonzero {
        out.push_str(&format!("        reader.require({value} != 0);\n"));
    }
    if let Some(max) = max {
        let amount = if matches!(field.ty, Type::List(_)) {
            format!("{value}.size()")
        } else {
            value.clone()
        };
        out.push_str(&format!("        reader.require({amount} <= {max}u);\n"));
    }
    for (rule, function) in [
        (nonempty, "is_nonempty"),
        (no_nul, "has_no_nul"),
        (absolute, "is_absolute"),
    ] {
        if *rule {
            out.push_str(&format!("        reader.require({function}({value}));\n"));
        }
    }
    out
}

/// `Wire<T>` for a struct made of `fields`.
fn wire_struct(name: &str, fields: &[Field], out: &mut String) {
    let sizes: Vec<_> = wire_fields(fields)
        .map(|field| format!("Wire<{}>::min_size", cpp_type(&field.ty)))
        .collect();
    let min_size = if sizes.is_empty() {
        "0".to_string()
    } else {
        sizes.join(" + ")
    };
    out.push_str(&format!(
        "template<>\nstruct Wire<{name}> {{\n    static constexpr size_t min_size = {min_size};\n\
         \x20   static void write(Writer& writer, {name} const& value)\n    {{\n"
    ));
    for field in wire_fields(fields) {
        out.push_str(&format!(
            "        writer.write(value.{});\n",
            member(&field.name)
        ));
    }
    out.push_str(&format!(
        "    }}\n    static {name} read(Reader& reader)\n    {{\n        {name} value;\n"
    ));
    for field in wire_fields(fields) {
        out.push_str(&format!(
            "        value.{} = reader.read<{}>();\n{}",
            member(&field.name),
            cpp_type(&field.ty),
            rule_check(field)
        ));
    }
    out.push_str("        return value;\n    }\n};\n\n");
}

fn wire_case(scope: &str, variant: &Variant, out: &mut String) {
    let name = format!("{scope}::{}", variant.name);
    match &variant.payload {
        Payload::Fields(fields) => wire_struct(&name, fields, out),
        Payload::Unit => out.push_str(&format!(
            "template<>\nstruct Wire<{name}> : EmptyWire<{name}> {{ }};\n\n"
        )),
        Payload::Wrap(ty) => out.push_str(&format!(
            "template<>\nstruct Wire<{name}> : WrapperWire<{name}, {}> {{ }};\n\n",
            cpp_type(ty)
        )),
    }
}

fn wire_item(item: &Item, out: &mut String) {
    let name = format!("protocol::{}", item.name);
    match &item.kind {
        Kind::Enum { choices, .. } => out.push_str(&format!(
            "template<>\nstruct Wire<{name}> : EnumWire<{name}, {}> {{ }};\n\n",
            choices.len()
        )),
        Kind::Flags(flags) => out.push_str(&format!(
            "template<>\nstruct Wire<{name}> : FlagsWire<{name}, {}> {{ }};\n\n",
            (1u32 << flags.len()) - 1
        )),
        Kind::Struct { fields, .. } => wire_struct(&name, fields, out),
        Kind::Union(variants) => {
            for variant in variants {
                wire_case(&name, variant, out);
            }
            out.push_str(&format!(
                "template<>\nstruct Wire<{name}> {{\n    static constexpr size_t min_size = 1;\n\
                 \x20   static void write(Writer& writer, {name} const& value) {{ write_variant<u8>(writer, value.value); }}\n\
                 \x20   static {name} read(Reader& reader) {{ return {{ read_variant<u8, decltype({name}::value)>(reader) }}; }}\n}};\n\n"
            ));
        }
    }
}

pub fn render_source(schema: &Schema) -> String {
    let mut out = String::from(NOTE);
    out.push_str("\n#include \"protocol.h\"\n#include \"wire.h\"\n\nnamespace solene::wire {\n\n");
    for item in &schema.items {
        wire_item(item, &mut out);
    }
    for group in groups(schema) {
        for variant in group.variants {
            wire_case(&format!("protocol::{}", group.namespace), variant, &mut out);
        }
    }
    out.push_str("}\n\nnamespace solene::protocol {\n\n");
    for group in groups(schema) {
        let alias = group.alias;
        out.push_str(&format!(
            "ErrorOr<{alias}> decode_{}(ReadonlyBytes message)\n{{\n    return wire::decode_message<{alias}>(message);\n}}\n\n",
            alias.to_lowercase()
        ));
    }
    out.push_str(
        "template<typename Message>\nvoid encode(Vector<u8>& out, Message const& message)\n{\n    \
         wire::Writer writer { out };\n    writer.write(Message::TAG);\n    writer.write(message);\n}\n\n",
    );
    for group in groups(schema) {
        for variant in group.variants {
            out.push_str(&format!(
                "template void encode(Vector<u8>&, {}::{} const&);\n",
                group.namespace, variant.name
            ));
        }
    }
    out.push('\n');
    out.push_str("}\n");
    out
}
