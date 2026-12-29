//! Reads `bridge/protocol.schema` into a checked tree.

use std::collections::HashSet;
use std::fmt;

/// Schema name and `solene_core` name of every ID type.
pub const IDS: &[(&str, &str)] = &[
    ("view", "ViewId"),
    ("request", "RequestId"),
    ("frame", "FrameId"),
    ("permission", "PermissionId"),
    ("auth", "AuthId"),
    ("file_picker", "FilePickerId"),
    ("download_path", "DownloadPathId"),
    ("clipboard_read", "ClipboardReadId"),
];
const NUMBERS: &[&str] = &["u8", "u32", "i32", "u64", "i64", "f32", "f64"];
const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "box", "break", "const", "continue", "crate", "do", "dyn", "else",
    "enum", "extern", "false", "final", "fn", "for", "if", "impl", "in", "let", "loop", "macro",
    "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "return", "self", "static",
    "struct", "super", "trait", "true", "try", "type", "typeof", "unsized", "use", "virtual",
    "where", "while", "yield",
];

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Bool,
    Number(&'static str),
    Id(usize),
    Str,
    Bytes,
    Pixels,
    Fds,
    Opt(Box<Type>),
    List(Box<Type>),
    Result(Box<Type>, Box<Type>),
    Tuple(Vec<Type>),
    Named(String),
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool => f.write_str("bool"),
            Self::Number(name) => f.write_str(name),
            Self::Id(index) => f.write_str(IDS[*index].0),
            Self::Str => f.write_str("str"),
            Self::Bytes => f.write_str("bytes"),
            Self::Pixels => f.write_str("pixels"),
            Self::Fds => f.write_str("fds"),
            Self::Opt(inner) => write!(f, "opt<{inner}>"),
            Self::List(inner) => write!(f, "list<{inner}>"),
            Self::Result(ok, error) => write!(f, "result<{ok},{error}>"),
            Self::Tuple(items) => {
                f.write_str("(")?;
                for item in items {
                    write!(f, "{item},")?;
                }
                f.write_str(")")
            }
            Self::Named(name) => f.write_str(name),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rules {
    pub nonzero: bool,
    pub nonempty: bool,
    pub no_nul: bool,
    pub absolute: bool,
    pub max: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub docs: Vec<String>,
    pub name: String,
    pub ty: Type,
    pub rules: Rules,
    pub about: bool,
    pub bridge_only: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Payload {
    Unit,
    Wrap(Type),
    Fields(Vec<Field>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub docs: Vec<String>,
    pub name: String,
    pub payload: Payload,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Enum {
        choices: Vec<Variant>,
        default: Option<String>,
    },
    Flags(Vec<Field>),
    Struct {
        fields: Vec<Field>,
        copy: bool,
        default: bool,
    },
    Union(Vec<Variant>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub docs: Vec<String>,
    pub name: String,
    pub kind: Kind,
}

#[derive(Debug, Default)]
pub struct Schema {
    pub items: Vec<Item>,
    pub commands: Vec<Variant>,
    pub events: Vec<Variant>,
}

impl Schema {
    /// True when `test` holds for `ty` or anything inside it.
    pub fn contains(&self, ty: &Type, test: &dyn Fn(&Type) -> bool) -> bool {
        if test(ty) {
            return true;
        }
        match ty {
            Type::Opt(inner) | Type::List(inner) => self.contains(inner, test),
            Type::Result(ok, error) => self.contains(ok, test) || self.contains(error, test),
            Type::Tuple(items) => items.iter().any(|item| self.contains(item, test)),
            Type::Named(name) => self
                .items
                .iter()
                .find(|item| item.name == *name)
                .is_some_and(|item| match &item.kind {
                    Kind::Enum { .. } | Kind::Flags(_) => false,
                    Kind::Struct { fields, .. } => {
                        fields.iter().any(|field| self.contains(&field.ty, test))
                    }
                    Kind::Union(variants) => variants
                        .iter()
                        .any(|variant| self.payload_contains(&variant.payload, test)),
                }),
            _ => false,
        }
    }

    pub fn payload_contains(&self, payload: &Payload, test: &dyn Fn(&Type) -> bool) -> bool {
        match payload {
            Payload::Unit => false,
            Payload::Wrap(ty) => self.contains(ty, test),
            Payload::Fields(fields) => fields.iter().any(|field| self.contains(&field.ty, test)),
        }
    }

    /// Identifies the wire format. Comments and blank lines do not change it.
    pub fn hash(&self) -> u64 {
        let mut text = String::from("solene-wire-1\n");
        let fields = |text: &mut String, fields: &[Field]| {
            for field in fields {
                let Field {
                    name,
                    ty,
                    rules,
                    bridge_only,
                    ..
                } = field;
                text.push_str(&format!("{name}:{ty}:{rules:?}:{bridge_only};"));
            }
        };
        let variants = |text: &mut String, variants: &[Variant]| {
            for variant in variants {
                text.push_str(&variant.name);
                match &variant.payload {
                    Payload::Unit => {}
                    Payload::Wrap(ty) => text.push_str(&format!("({ty})")),
                    Payload::Fields(list) => {
                        text.push('{');
                        fields(text, list);
                        text.push('}');
                    }
                }
                text.push('\n');
            }
        };
        for item in &self.items {
            text.push_str(&format!("{} = ", item.name));
            match &item.kind {
                Kind::Enum { choices, .. } => variants(&mut text, choices),
                Kind::Flags(list) => fields(&mut text, list),
                Kind::Struct { fields: list, .. } => fields(&mut text, list),
                Kind::Union(list) => variants(&mut text, list),
            }
            text.push('\n');
        }
        text.push_str("commands\n");
        variants(&mut text, &self.commands);
        text.push_str("events\n");
        variants(&mut text, &self.events);
        // FNV-1a, 64 bit.
        text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    }
}

pub fn parse(text: &str) -> Result<Schema, String> {
    let mut parser = Parser {
        lines: text
            .lines()
            .enumerate()
            .map(|(index, line)| (index + 1, line.trim()))
            .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
            .collect(),
        next: 0,
        known: HashSet::new(),
    };
    parser
        .schema()
        .map_err(|error| format!("bridge/protocol.schema:{}: {error}", parser.line_number()))
}

struct Parser<'a> {
    lines: Vec<(usize, &'a str)>,
    next: usize,
    known: HashSet<String>,
}

impl<'a> Parser<'a> {
    fn line_number(&self) -> usize {
        self.lines
            .get(self.next.saturating_sub(1))
            .map_or(0, |(number, _)| *number)
    }

    fn line(&mut self) -> Option<&'a str> {
        let line = self.lines.get(self.next)?.1;
        self.next += 1;
        Some(line)
    }

    /// The next line that is not a doc comment, with the docs above it.
    fn documented_line(&mut self) -> Option<(Vec<String>, &'a str)> {
        let mut docs = Vec::new();
        loop {
            let line = self.line()?;
            match line.strip_prefix("///") {
                Some(doc) => docs.push(doc.trim().to_string()),
                None => return Some((docs, line)),
            }
        }
    }

    fn schema(&mut self) -> Result<Schema, String> {
        let mut schema = Schema::default();
        while let Some((docs, line)) = self.documented_line() {
            let (keyword, rest) = line
                .split_once(' ')
                .ok_or_else(|| format!("cannot read `{line}`"))?;
            if keyword == "command" || keyword == "event" {
                let mut variant = self.variant(docs, rest)?;
                let list = if keyword == "command" {
                    let mut fields = match variant.payload {
                        Payload::Unit => Vec::new(),
                        Payload::Fields(fields) => fields,
                        Payload::Wrap(_) => return Err("a command lists its own fields".into()),
                    };
                    if fields.iter().any(|field| field.name == "request_id") {
                        return Err("`request_id` is implied for a command".into());
                    }
                    fields.insert(0, request_id());
                    variant.payload = Payload::Fields(fields);
                    &mut schema.commands
                } else {
                    &mut schema.events
                };
                if list.iter().any(|known| known.name == variant.name) {
                    return Err(format!("`{}` is declared twice", variant.name));
                }
                list.push(variant);
                continue;
            }
            let item = self.item(docs, keyword, rest)?;
            if !self.known.insert(item.name.clone()) {
                return Err(format!("`{}` is declared twice", item.name));
            }
            schema.items.push(item);
        }
        if schema.commands.len() > 250 || schema.events.len() > 250 {
            // AK::Variant switches to a wider index at 255 alternatives.
            return Err("more than 250 commands or events".into());
        }
        Ok(schema)
    }

    fn item(&mut self, docs: Vec<String>, keyword: &str, rest: &str) -> Result<Item, String> {
        let mut words = rest
            .strip_suffix('{')
            .ok_or("expected `{` at the end of the line")?
            .split_whitespace();
        let name = type_name(words.next().unwrap_or_default())?;
        let options: Vec<&str> = words.collect();
        let allowed = |known: &[&str]| match options.iter().find(|word| !known.contains(word)) {
            Some(word) => Err(format!("unknown option `{word}`")),
            None => Ok(()),
        };
        let kind = match keyword {
            "enum" => {
                let default = options.iter().find_map(|word| {
                    let name = word.strip_prefix("default(")?.strip_suffix(')')?;
                    Some(name.to_string())
                });
                if options.len() != usize::from(default.is_some()) {
                    return Err("an enum only takes `default(Name)`".into());
                }
                let choices = self.variants()?;
                if choices.iter().any(|choice| choice.payload != Payload::Unit) {
                    return Err("an enum has no fields; use `union`".into());
                }
                if let Some(default) = &default
                    && !choices.iter().any(|choice| choice.name == *default)
                {
                    return Err(format!("`{default}` is not a choice"));
                }
                Kind::Enum { choices, default }
            }
            "union" => {
                allowed(&[])?;
                Kind::Union(self.variants()?)
            }
            "struct" => {
                allowed(&["copy", "default"])?;
                Kind::Struct {
                    fields: self.fields()?,
                    copy: options.contains(&"copy"),
                    default: options.contains(&"default"),
                }
            }
            "flags" => {
                allowed(&[])?;
                let mut flags = Vec::new();
                loop {
                    let (docs, line) = self.documented_line().ok_or("missing `}`")?;
                    if line == "}" {
                        break;
                    }
                    flags.push(Field {
                        docs,
                        name: field_name(line)?,
                        ..plain_field(Type::Bool)
                    });
                }
                if flags.is_empty() || flags.len() > 8 {
                    return Err("flags hold 1 to 8 booleans".into());
                }
                Kind::Flags(flags)
            }
            other => return Err(format!("unknown keyword `{other}`")),
        };
        Ok(Item { docs, name, kind })
    }

    fn variants(&mut self) -> Result<Vec<Variant>, String> {
        let mut variants: Vec<Variant> = Vec::new();
        loop {
            let (docs, line) = self.documented_line().ok_or("missing `}`")?;
            if line == "}" {
                break;
            }
            let variant = self.variant(docs, line)?;
            if variants.iter().any(|known| known.name == variant.name) {
                return Err(format!("`{}` is declared twice", variant.name));
            }
            variants.push(variant);
        }
        if variants.is_empty() || variants.len() > 250 {
            return Err("expected 1 to 250 choices".into());
        }
        Ok(variants)
    }

    fn variant(&mut self, docs: Vec<String>, line: &str) -> Result<Variant, String> {
        let (name, payload) = if let Some(name) = line.strip_suffix('{') {
            (name.trim(), Payload::Fields(self.fields()?))
        } else if let Some((name, ty)) =
            line.strip_suffix(')').and_then(|line| line.split_once('('))
        {
            (name, Payload::Wrap(self.ty(ty)?))
        } else {
            (line, Payload::Unit)
        };
        Ok(Variant {
            docs,
            name: type_name(name)?,
            payload,
        })
    }

    fn fields(&mut self) -> Result<Vec<Field>, String> {
        let mut fields: Vec<Field> = Vec::new();
        loop {
            let (docs, line) = self.documented_line().ok_or("missing `}`")?;
            if line == "}" {
                break;
            }
            let field = self.field(docs, line)?;
            if fields.iter().any(|known| known.name == field.name) {
                return Err(format!("field `{}` is declared twice", field.name));
            }
            fields.push(field);
        }
        if fields.is_empty() {
            return Err("expected at least one field".into());
        }
        Ok(fields)
    }

    fn field(&self, docs: Vec<String>, line: &str) -> Result<Field, String> {
        let mut parts = line.split(" @");
        let (name, ty) = parts
            .next()
            .and_then(|field| field.split_once(':'))
            .ok_or_else(|| format!("expected `name: type`, found `{line}`"))?;
        let mut field = Field {
            docs,
            name: field_name(name)?,
            ..plain_field(self.ty(ty)?)
        };
        for attribute in parts {
            let fits = match attribute.trim() {
                "nonzero" => {
                    field.rules.nonzero = true;
                    matches!(field.ty, Type::Id(_) | Type::Number("u8" | "u32" | "u64"))
                }
                "nonempty" => {
                    field.rules.nonempty = true;
                    text_inside(&field.ty)
                }
                "no_nul" => {
                    field.rules.no_nul = true;
                    text_inside(&field.ty)
                }
                "absolute" => {
                    field.rules.absolute = true;
                    text_inside(&field.ty)
                }
                "about" => {
                    field.about = true;
                    is_view(&field.ty)
                }
                "bridge" => {
                    field.bridge_only = true;
                    !matches!(
                        field.ty,
                        Type::Result(..) | Type::Named(_) | Type::Pixels | Type::Fds
                    )
                }
                other => {
                    let limit = other
                        .strip_prefix("max(")
                        .and_then(|limit| limit.strip_suffix(')'))
                        .and_then(|limit| limit.parse().ok())
                        .ok_or_else(|| format!("unknown attribute `@{other}`"))?;
                    field.rules.max = Some(limit);
                    matches!(field.ty, Type::List(_) | Type::Number("u8" | "u32" | "u64"))
                }
            };
            if !fits {
                return Err(format!("`@{attribute}` does not fit `{}`", field.ty));
            }
        }
        Ok(field)
    }

    fn ty(&self, text: &str) -> Result<Type, String> {
        let text = text.trim();
        if let Some(index) = IDS.iter().position(|(name, _)| *name == text) {
            return Ok(Type::Id(index));
        }
        if let Some(name) = NUMBERS.iter().find(|name| **name == text) {
            return Ok(Type::Number(name));
        }
        let inner = |prefix: &str, end: char| {
            text.strip_prefix(prefix)
                .and_then(|text| text.strip_suffix(end))
        };
        Ok(match text {
            "bool" => Type::Bool,
            "str" => Type::Str,
            "bytes" => Type::Bytes,
            "pixels" => Type::Pixels,
            "fds" => Type::Fds,
            _ => {
                if let Some(inner) = inner("opt<", '>') {
                    Type::Opt(Box::new(self.ty(inner)?))
                } else if let Some(inner) = inner("list<", '>') {
                    Type::List(Box::new(self.ty(inner)?))
                } else if let Some(inner) = inner("result<", '>') {
                    let (ok, error) = inner.split_once(',').ok_or("result<T, E> takes two")?;
                    Type::Result(Box::new(self.ty(ok)?), Box::new(self.ty(error)?))
                } else if let Some(inner) = inner("(", ')') {
                    let items = inner
                        .split(',')
                        .map(|item| self.ty(item))
                        .collect::<Result<Vec<_>, _>>()?;
                    let same = items.iter().all(|item| *item == items[0]);
                    if !(2..=4).contains(&items.len()) || !same {
                        return Err("a tuple holds 2 to 4 values of one type".into());
                    }
                    Type::Tuple(items)
                } else if self.known.contains(text) {
                    Type::Named(text.to_string())
                } else {
                    return Err(format!("`{text}` is not a type declared above this line"));
                }
            }
        })
    }
}

fn request_id() -> Field {
    Field {
        name: "request_id".to_string(),
        ..plain_field(Type::Id(1))
    }
}

fn plain_field(ty: Type) -> Field {
    Field {
        docs: Vec::new(),
        name: String::new(),
        ty,
        rules: Rules::default(),
        about: false,
        bridge_only: false,
    }
}

fn text_inside(ty: &Type) -> bool {
    match ty {
        Type::Str => true,
        Type::Opt(inner) | Type::List(inner) => text_inside(inner),
        _ => false,
    }
}

/// `view` or `opt<view>`.
pub fn is_view(ty: &Type) -> bool {
    match ty {
        Type::Id(0) => true,
        Type::Opt(inner) => **inner == Type::Id(0),
        _ => false,
    }
}

fn type_name(name: &str) -> Result<String, String> {
    let valid = name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.chars().all(|c| c.is_ascii_alphanumeric());
    if valid {
        Ok(name.to_string())
    } else {
        Err(format!("`{name}` is not a CamelCase name"))
    }
}

fn field_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    let valid = name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !valid {
        Err(format!("`{name}` is not a snake_case name"))
    } else if RUST_KEYWORDS.contains(&name) {
        Err(format!("`{name}` is a Rust keyword"))
    } else {
        Ok(name.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(text: &str) -> String {
        parse(text).unwrap_err()
    }

    #[test]
    fn reads_every_construct() {
        let schema = parse(
            "# note\nenum Mode default(Off) {\n Off\n /// Doc.\n On\n}\n\
             flags Keys {\n alt\n}\n\
             struct Size copy {\n area: (u32, u32)\n}\n\
             union Input {\n Text(str)\n Range {\n start: i32\n }\n Clear\n}\n\
             command Go {\n view_id: view\n path: opt<str> @absolute @no_nul\n}\n\
             command Quit\n\
             event Done {\n who: opt<view> @about\n sizes: list<Size>\n}\n",
        )
        .unwrap();
        assert_eq!(schema.items.len(), 4);
        let Payload::Fields(fields) = &schema.commands[0].payload else {
            panic!("command without fields");
        };
        assert_eq!(fields[0].name, "request_id");
        assert!(fields[2].rules.absolute && fields[2].rules.no_nul);
        assert_eq!(schema.commands[1].name, "Quit");
        assert!(!schema.payload_contains(&schema.events[0].payload, &|ty| *ty == Type::Fds));
    }

    #[test]
    fn mistakes_name_the_line() {
        assert!(error("\ncommand A {\n x: nope\n}").contains("schema:3: `nope` is not a type"));
        assert!(error("command A {\n x: u32").contains("missing `}`"));
        assert!(error("command A\ncommand A").contains("declared twice"));
        assert!(error("command A {\n request_id: request\n}").contains("implied"));
        assert!(error("command A {\n x: bool @nonzero\n}").contains("does not fit"));
        assert!(error("command A {\n x: u32 @what\n}").contains("unknown attribute"));
        assert!(error("command A {\n type: u32\n}").contains("Rust keyword"));
        assert!(error("struct A big {\n x: u32\n}").contains("unknown option"));
        assert!(error("struct A {\n x: (u32, f32)\n}").contains("one type"));
    }

    #[test]
    fn hash_follows_the_wire_format_and_not_the_comments() {
        let base = parse("command A {\n x: u32\n}").unwrap().hash();
        let commented = parse("# hi\n/// Doc.\ncommand A {\n\n x: u32\n}");
        assert_eq!(base, commented.unwrap().hash());
        for changed in ["x: i32", "y: u32", "x: u32 @max(3)", "x: u32\n y: u32"] {
            let text = format!("command A {{\n {changed}\n}}");
            assert_ne!(base, parse(&text).unwrap().hash(), "{changed}");
        }
    }
}
