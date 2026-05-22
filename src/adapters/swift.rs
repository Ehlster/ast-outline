use super::base::{collapse_ws, count_parse_errors, field_text, LanguageAdapter};
use crate::core::{CallKind, CallSite, Declaration, DeclarationKind, ImportBinding, ParseResult};
use ast_grep_core::{Doc, Node};
use std::path::Path;

pub struct SwiftAdapter;

impl LanguageAdapter for SwiftAdapter {
    fn language_name(&self) -> &'static str {
        "swift"
    }

    fn parse<'a, D: Doc>(&self, path: &Path, source: &[u8], root: Node<'a, D>) -> ParseResult {
        let mut decls = Vec::new();
        let mut imports = Vec::new();
        for child in root.children() {
            if !child.is_named() {
                continue;
            }
            let kind = child.kind();
            let kind: &str = kind.as_ref();
            if kind == "import_declaration" {
                if let Some(b) = _import_to_binding(&child, source) {
                    imports.push(b);
                }
            } else if let Some(decl) = _decl_from_node(&child, source, None) {
                decls.push(decl);
            }
        }
        ParseResult {
            path: path.to_path_buf(),
            language: self.language_name(),
            source: source.to_vec(),
            line_count: source.iter().filter(|&&b| b == b'\n').count() + 1,
            declarations: decls,
            error_count: count_parse_errors(root.clone()),
            imports,
        }
    }
}

fn _decl_from_node<'a, D: Doc>(
    node: &Node<'a, D>,
    src: &[u8],
    parent: Option<&str>,
) -> Option<Declaration> {
    let kind = node.kind();
    let kind: &str = kind.as_ref();
    match kind {
        "class_declaration" => Some(_class_like_to_decl(node, src)),
        "protocol_declaration" => Some(_protocol_to_decl(node, src)),
        "function_declaration" | "protocol_function_declaration" => {
            Some(_function_to_decl(node, src, parent.is_some()))
        }
        "init_declaration" => Some(_init_to_decl(node, src)),
        "deinit_declaration" => Some(_deinit_to_decl(node, src)),
        "subscript_declaration" => Some(_subscript_to_decl(node, src)),
        "property_declaration" | "protocol_property_declaration" => {
            _property_to_decl(node, src, parent)
        }
        "typealias_declaration" | "associatedtype_declaration" => _typealias_to_decl(node, src),
        "operator_declaration" => Some(_operator_to_decl(node, src)),
        "macro_declaration" => Some(_macro_to_decl(node, src)),
        // `enum_entry` is intentionally not handled here: `case foo, bar`
        // expands to multiple Declarations, which this single-Option helper
        // can't represent. `_body_children` calls `_enum_entry_to_decl`
        // directly so every case is emitted.
        _ => None,
    }
}

/// Container for class/struct/enum/actor/extension — tree-sitter-swift
/// folds all five into the same `class_declaration` node and tags them
/// via the `declaration_kind` field.
fn _class_like_to_decl<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Declaration {
    let dk = _declaration_kind_token(node, src);
    let (kind, native_kind) = match dk.as_str() {
        "struct" => (DeclarationKind::Struct, None),
        "enum" => (DeclarationKind::Enum, None),
        "actor" => (DeclarationKind::Class, Some("actor".to_string())),
        "extension" => (DeclarationKind::Class, Some("extension".to_string())),
        _ => (DeclarationKind::Class, None),
    };

    let name = _type_name(node, src);
    let attrs = _attributes(node, src);
    let docs = _docs(node);
    let visibility = _visibility(node);
    let bases = _inheritance_bases(node, src);
    let signature = _type_signature(node, src);
    let children = _body_children(node, src, kind);

    let range = node.range();
    Declaration {
        kind,
        name,
        signature,
        bases,
        attrs,
        docs,
        docs_inside: false,
        visibility,
        start_line: node.start_pos().line() + 1,
        end_line: node.end_pos().line() + 1,
        start_byte: range.start,
        end_byte: range.end,
        doc_start_byte: _doc_start(node),
        native_kind,
        modifiers: Vec::new(),
        deprecated: false,
        children,
        calls: Vec::new(),
    }
}

fn _protocol_to_decl<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Declaration {
    let name = field_text(node, "name").unwrap_or_else(|| "?".to_string());
    let attrs = _attributes(node, src);
    let docs = _docs(node);
    let visibility = _visibility(node);
    let bases = _inheritance_bases(node, src);
    let signature = _type_signature(node, src);
    let children = _body_children(node, src, DeclarationKind::Interface);

    let range = node.range();
    Declaration {
        kind: DeclarationKind::Interface,
        name,
        signature,
        bases,
        attrs,
        docs,
        docs_inside: false,
        visibility,
        start_line: node.start_pos().line() + 1,
        end_line: node.end_pos().line() + 1,
        start_byte: range.start,
        end_byte: range.end,
        doc_start_byte: _doc_start(node),
        native_kind: Some("protocol".to_string()),
        modifiers: Vec::new(),
        deprecated: false,
        children,
        calls: Vec::new(),
    }
}

fn _function_to_decl<'a, D: Doc>(
    node: &Node<'a, D>,
    src: &[u8],
    is_method: bool,
) -> Declaration {
    let name = _function_name(node, src);
    let attrs = _attributes(node, src);
    let docs = _docs(node);
    let visibility = _visibility(node);
    let signature = _callable_signature(node, src);
    let calls = _extract_calls(node, src);

    let range = node.range();
    Declaration {
        kind: if is_method {
            DeclarationKind::Method
        } else {
            DeclarationKind::Function
        },
        name,
        signature,
        bases: Vec::new(),
        attrs,
        docs,
        docs_inside: false,
        visibility,
        start_line: node.start_pos().line() + 1,
        end_line: node.end_pos().line() + 1,
        start_byte: range.start,
        end_byte: range.end,
        doc_start_byte: _doc_start(node),
        native_kind: None,
        modifiers: Vec::new(),
        deprecated: false,
        children: Vec::new(),
        calls,
    }
}

fn _init_to_decl<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Declaration {
    let attrs = _attributes(node, src);
    let docs = _docs(node);
    let visibility = _visibility(node);
    let signature = _callable_signature(node, src);
    let calls = _extract_calls(node, src);

    let range = node.range();
    Declaration {
        kind: DeclarationKind::Constructor,
        name: "init".to_string(),
        signature,
        bases: Vec::new(),
        attrs,
        docs,
        docs_inside: false,
        visibility,
        start_line: node.start_pos().line() + 1,
        end_line: node.end_pos().line() + 1,
        start_byte: range.start,
        end_byte: range.end,
        doc_start_byte: _doc_start(node),
        native_kind: None,
        modifiers: Vec::new(),
        deprecated: false,
        children: Vec::new(),
        calls,
    }
}

fn _deinit_to_decl<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Declaration {
    let attrs = _attributes(node, src);
    let docs = _docs(node);
    let signature = _callable_signature(node, src);
    let calls = _extract_calls(node, src);

    let range = node.range();
    Declaration {
        kind: DeclarationKind::Destructor,
        name: "deinit".to_string(),
        signature,
        bases: Vec::new(),
        attrs,
        docs,
        docs_inside: false,
        visibility: String::new(),
        start_line: node.start_pos().line() + 1,
        end_line: node.end_pos().line() + 1,
        start_byte: range.start,
        end_byte: range.end,
        doc_start_byte: _doc_start(node),
        native_kind: None,
        modifiers: Vec::new(),
        deprecated: false,
        children: Vec::new(),
        calls,
    }
}

fn _subscript_to_decl<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Declaration {
    let attrs = _attributes(node, src);
    let docs = _docs(node);
    let visibility = _visibility(node);
    let signature = _callable_signature(node, src);

    let range = node.range();
    Declaration {
        kind: DeclarationKind::Indexer,
        name: "subscript".to_string(),
        signature,
        bases: Vec::new(),
        attrs,
        docs,
        docs_inside: false,
        visibility,
        start_line: node.start_pos().line() + 1,
        end_line: node.end_pos().line() + 1,
        start_byte: range.start,
        end_byte: range.end,
        doc_start_byte: _doc_start(node),
        native_kind: None,
        modifiers: Vec::new(),
        deprecated: false,
        children: Vec::new(),
        calls: Vec::new(),
    }
}

fn _property_to_decl<'a, D: Doc>(
    node: &Node<'a, D>,
    src: &[u8],
    _parent: Option<&str>,
) -> Option<Declaration> {
    let name = _property_name(node)?;
    let attrs = _attributes(node, src);
    let docs = _docs(node);
    let visibility = _visibility(node);
    let signature = _property_signature(node, src);
    let kind = if _has_computed_block(node) {
        DeclarationKind::Property
    } else {
        DeclarationKind::Field
    };

    let range = node.range();
    Some(Declaration {
        kind,
        name,
        signature,
        bases: Vec::new(),
        attrs,
        docs,
        docs_inside: false,
        visibility,
        start_line: node.start_pos().line() + 1,
        end_line: node.end_pos().line() + 1,
        start_byte: range.start,
        end_byte: range.end,
        doc_start_byte: _doc_start(node),
        native_kind: None,
        modifiers: Vec::new(),
        deprecated: false,
        children: Vec::new(),
        calls: Vec::new(),
    })
}

fn _typealias_to_decl<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Option<Declaration> {
    let name = field_text(node, "name")?;
    let attrs = _attributes(node, src);
    let docs = _docs(node);
    let visibility = _visibility(node);
    let signature = collapse_ws(&_text_no_annotations(node, src))
        .trim_end_matches(';')
        .to_string();

    let range = node.range();
    Some(Declaration {
        kind: DeclarationKind::Delegate,
        name,
        signature,
        bases: Vec::new(),
        attrs,
        docs,
        docs_inside: false,
        visibility,
        start_line: node.start_pos().line() + 1,
        end_line: node.end_pos().line() + 1,
        start_byte: range.start,
        end_byte: range.end,
        doc_start_byte: _doc_start(node),
        native_kind: None,
        modifiers: Vec::new(),
        deprecated: false,
        children: Vec::new(),
        calls: Vec::new(),
    })
}

fn _operator_to_decl<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Declaration {
    // The operator token itself is either a `custom_operator` or one of the
    // bang/punctuation children. The first such child is the name.
    let mut name = String::new();
    for c in node.children() {
        let k = c.kind();
        let k: &str = k.as_ref();
        if matches!(k, "custom_operator" | "bang") {
            name = String::from_utf8_lossy(&src[c.range()]).to_string();
            break;
        }
    }
    if name.is_empty() {
        name = "operator".to_string();
    }
    let signature = collapse_ws(&String::from_utf8_lossy(&src[node.range()])).to_string();

    let range = node.range();
    Declaration {
        kind: DeclarationKind::Operator,
        name,
        signature,
        bases: Vec::new(),
        attrs: Vec::new(),
        docs: _docs(node),
        docs_inside: false,
        visibility: String::new(),
        start_line: node.start_pos().line() + 1,
        end_line: node.end_pos().line() + 1,
        start_byte: range.start,
        end_byte: range.end,
        doc_start_byte: _doc_start(node),
        native_kind: None,
        modifiers: Vec::new(),
        deprecated: false,
        children: Vec::new(),
        calls: Vec::new(),
    }
}

fn _macro_to_decl<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Declaration {
    let name = node
        .children()
        .find(|c| c.kind() == "simple_identifier")
        .map(|c| String::from_utf8_lossy(&src[c.range()]).to_string())
        .unwrap_or_else(|| "?".to_string());
    let attrs = _attributes(node, src);
    let docs = _docs(node);
    let visibility = _visibility(node);
    let signature = _callable_signature(node, src);

    let range = node.range();
    Declaration {
        kind: DeclarationKind::Delegate,
        name,
        signature,
        bases: Vec::new(),
        attrs,
        docs,
        docs_inside: false,
        visibility,
        start_line: node.start_pos().line() + 1,
        end_line: node.end_pos().line() + 1,
        start_byte: range.start,
        end_byte: range.end,
        doc_start_byte: _doc_start(node),
        native_kind: Some("macro".to_string()),
        modifiers: Vec::new(),
        deprecated: false,
        children: Vec::new(),
        calls: Vec::new(),
    }
}

/// `case foo, bar(Int), baz = 1` parses as a single `enum_entry` whose
/// `name` field is the first identifier — additional cases land in
/// sibling positions inside the entry. We surface every `simple_identifier`
/// child as its own EnumMember so the outline lists each case.
fn _enum_entry_to_decl<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Option<Vec<Declaration>> {
    let mut out = Vec::new();
    let attrs = _attributes(node, src);
    let docs = _docs(node);
    let signature = collapse_ws(&_text_no_annotations(node, src))
        .trim_end_matches(&[' ', ','][..])
        .to_string();
    for c in node.children() {
        if c.kind() == "simple_identifier" {
            let name = String::from_utf8_lossy(&src[c.range()]).to_string();
            let r = c.range();
            out.push(Declaration {
                kind: DeclarationKind::EnumMember,
                name,
                signature: signature.clone(),
                bases: Vec::new(),
                attrs: attrs.clone(),
                docs: docs.clone(),
                docs_inside: false,
                visibility: String::new(),
                start_line: c.start_pos().line() + 1,
                end_line: c.end_pos().line() + 1,
                start_byte: r.start,
                end_byte: r.end,
                doc_start_byte: _doc_start(node),
                native_kind: None,
                modifiers: Vec::new(),
                deprecated: false,
                children: Vec::new(),
                calls: Vec::new(),
            });
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

// ---------------------------------------------------------------------------
// Body traversal
// ---------------------------------------------------------------------------

fn _body_children<'a, D: Doc>(
    node: &Node<'a, D>,
    src: &[u8],
    parent_kind: DeclarationKind,
) -> Vec<Declaration> {
    let mut out = Vec::new();
    let Some(body) = node.field("body") else {
        return out;
    };
    let parent_tag = parent_kind.as_str();
    for c in body.children() {
        if !c.is_named() {
            continue;
        }
        if c.kind() == "enum_entry" {
            if let Some(entries) = _enum_entry_to_decl(&c, src) {
                out.extend(entries);
            }
            continue;
        }
        if let Some(decl) = _decl_from_node(&c, src, Some(parent_tag)) {
            out.push(decl);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Name / signature helpers
// ---------------------------------------------------------------------------

fn _declaration_kind_token<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> String {
    if let Some(dk) = node.field("declaration_kind") {
        return String::from_utf8_lossy(&src[dk.range()]).trim().to_string();
    }
    "class".to_string()
}

fn _type_name<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> String {
    if let Some(n) = node.field("name") {
        return collapse_ws(&String::from_utf8_lossy(&src[n.range()]));
    }
    "?".to_string()
}

fn _function_name<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> String {
    if let Some(n) = node.field("name") {
        return String::from_utf8_lossy(&src[n.range()]).to_string();
    }
    "?".to_string()
}

fn _property_name<'a, D: Doc>(node: &Node<'a, D>) -> Option<String> {
    let pat = node.field("name")?;
    // Recursively find the first simple_identifier descendant of the pattern.
    fn walk<'b, D2: Doc>(n: &Node<'b, D2>) -> Option<String> {
        if n.kind() == "simple_identifier" {
            return Some(n.text().into_owned());
        }
        for c in n.children() {
            if let Some(v) = walk(&c) {
                return Some(v);
            }
        }
        None
    }
    walk(&pat)
}

fn _has_computed_block<'a, D: Doc>(node: &Node<'a, D>) -> bool {
    if node.field("computed_value").is_some() {
        return true;
    }
    node.children().any(|c| {
        matches!(
            c.kind().as_ref(),
            "computed_property" | "willset_didset_block" | "protocol_property_requirements"
        )
    })
}

fn _type_signature<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> String {
    let body_start = node.field("body").map(|b| b.range().start);
    let end = body_start.unwrap_or_else(|| node.range().end);
    let raw = String::from_utf8_lossy(&src[node.range().start..end]).into_owned();
    collapse_ws(&_strip_leading_attributes(&raw))
        .trim_end_matches(&[' ', '{', ';'][..])
        .to_string()
}

fn _callable_signature<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> String {
    let body = node
        .field("body")
        .or_else(|| node.children().find(|c| c.kind() == "function_body"));
    let end = body.map(|b| b.range().start).unwrap_or(node.range().end);
    let raw = String::from_utf8_lossy(&src[node.range().start..end]).into_owned();
    collapse_ws(&_strip_leading_attributes(&raw))
        .trim_end_matches(&[' ', '{', ';'][..])
        .to_string()
}

fn _property_signature<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> String {
    let mut cut = None;
    for c in node.children() {
        let k = c.kind();
        let k: &str = k.as_ref();
        if matches!(
            k,
            "computed_property" | "willset_didset_block" | "protocol_property_requirements"
        ) {
            cut = Some(c.range().start);
            break;
        }
    }
    let end = cut.unwrap_or(node.range().end);
    let raw = String::from_utf8_lossy(&src[node.range().start..end]).into_owned();
    collapse_ws(&_strip_leading_attributes(&raw))
        .trim_end_matches(&[' ', '{', ';'][..])
        .to_string()
}

fn _text_no_annotations<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> String {
    let raw = String::from_utf8_lossy(&src[node.range()]).into_owned();
    _strip_leading_attributes(&raw)
}

// ---------------------------------------------------------------------------
// Modifiers, attributes, visibility, inheritance
// ---------------------------------------------------------------------------

fn _modifiers_node<'a, D: Doc>(node: &Node<'a, D>) -> Option<Node<'a, D>> {
    node.children().find(|c| c.kind() == "modifiers")
}

fn _attributes<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(mods) = _modifiers_node(node) {
        for c in mods.children() {
            if c.kind() == "attribute" {
                out.push(collapse_ws(&String::from_utf8_lossy(&src[c.range()])));
            }
        }
    }
    // `class_declaration` / `protocol_declaration` may carry `attribute`
    // children outside `modifiers` too.
    for c in node.children() {
        if c.kind() == "attribute" {
            out.push(collapse_ws(&String::from_utf8_lossy(&src[c.range()])));
        }
    }
    out
}

fn _visibility<'a, D: Doc>(node: &Node<'a, D>) -> String {
    let Some(mods) = _modifiers_node(node) else {
        return String::new();
    };
    for c in mods.children() {
        if c.kind() == "visibility_modifier" {
            let text = c.text();
            let t = text.trim();
            // Treat `fileprivate` the same as `private` for outline-filtering
            // purposes: both mean "not part of the type's public surface".
            return if t == "fileprivate" {
                "private".to_string()
            } else {
                t.to_string()
            };
        }
    }
    String::new()
}

fn _inheritance_bases<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    for c in node.children() {
        if c.kind() == "inheritance_specifier" {
            let text = c
                .field("inherits_from")
                .map(|n| String::from_utf8_lossy(&src[n.range()]).into_owned())
                .unwrap_or_else(|| String::from_utf8_lossy(&src[c.range()]).into_owned());
            let t = collapse_ws(&text);
            if !t.is_empty() {
                out.push(t);
            }
        }
    }
    out
}

/// Strip any leading `@available(...)`, `@objc`, `@MainActor`, etc.
/// from a declaration's raw text before we collapse it into a signature.
fn _strip_leading_attributes(text: &str) -> String {
    let mut s = text.trim_start();
    while s.starts_with('@') {
        let bytes = s.as_bytes();
        let mut i = 1;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
        {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'(' {
            let mut depth = 1;
            i += 1;
            while i < bytes.len() && depth > 0 {
                match bytes[i] {
                    b'"' | b'\'' => i = _skip_string(s, i, bytes[i]),
                    b'(' => {
                        depth += 1;
                        i += 1;
                    }
                    b')' => {
                        depth -= 1;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
        }
        if i < s.len() {
            s = s[i..].trim_start();
        } else {
            return String::new();
        }
    }
    s.to_string()
}

fn _skip_string(s: &str, mut i: usize, quote: u8) -> usize {
    i += 1;
    let bytes = s.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == quote {
            return i + 1;
        }
        i += 1;
    }
    i
}

// ---------------------------------------------------------------------------
// Doc comments — Swift uses `///` and `/** */`. tree-sitter-swift surfaces
// both as `comment` / `multiline_comment` tokens via the prev() sibling
// chain.
// ---------------------------------------------------------------------------

fn _docs<'a, D: Doc>(node: &Node<'a, D>) -> Vec<String> {
    let mut docs = Vec::new();
    let mut sib = node.prev();
    while let Some(s) = sib {
        if _is_doc_comment(&s) {
            docs.push(s.text().into_owned());
            sib = s.prev();
        } else {
            break;
        }
    }
    docs.reverse();
    docs
}

fn _is_doc_comment<'a, D: Doc>(s: &Node<'a, D>) -> bool {
    let k = s.kind();
    let k: &str = k.as_ref();
    let text = s.text();
    let txt = text.as_ref();
    (k == "comment" && txt.starts_with("///"))
        || (k == "multiline_comment" && txt.starts_with("/**"))
}

fn _doc_start<'a, D: Doc>(node: &Node<'a, D>) -> usize {
    let mut start = node.range().start;
    let mut sib = node.prev();
    while let Some(s) = sib {
        if _is_doc_comment(&s) {
            start = s.range().start;
            sib = s.prev();
        } else {
            break;
        }
    }
    start
}

// ---------------------------------------------------------------------------
// Imports
// ---------------------------------------------------------------------------

fn _import_to_binding<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Option<ImportBinding> {
    let ident = node.children().find(|c| c.kind() == "identifier")?;
    let module = collapse_ws(&String::from_utf8_lossy(&src[ident.range()]));
    let local = module.split('.').next_back().unwrap_or(&module).to_string();
    Some(ImportBinding {
        local,
        module,
        line: node.start_pos().line() as u32 + 1,
    })
}

// ---------------------------------------------------------------------------
// Call-site extraction — minimal: walk the function body for
// `call_expression` and emit a CallSite per match.
// ---------------------------------------------------------------------------

fn _extract_calls<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Vec<CallSite> {
    let mut out = Vec::new();
    let body = node
        .field("body")
        .or_else(|| node.children().find(|c| c.kind() == "function_body"));
    if let Some(b) = body {
        _walk_calls(&b, src, &mut out);
    }
    out
}

fn _walk_calls<'a, D: Doc>(node: &Node<'a, D>, src: &[u8], out: &mut Vec<CallSite>) {
    let kind = node.kind();
    let kind: &str = kind.as_ref();
    if matches!(
        kind,
        "function_declaration"
            | "init_declaration"
            | "deinit_declaration"
            | "subscript_declaration"
            | "class_declaration"
            | "protocol_declaration"
            | "lambda_literal"
            | "macro_declaration"
    ) {
        return;
    }
    if kind == "call_expression" {
        if let Some(cs) = _call_site(node, src) {
            out.push(cs);
        }
    }
    for c in node.children() {
        _walk_calls(&c, src, out);
    }
}

fn _call_site<'a, D: Doc>(node: &Node<'a, D>, src: &[u8]) -> Option<CallSite> {
    // tree-sitter-swift's `call_expression` is positional: the callee is the
    // first named child, followed by a `call_suffix`/`value_arguments`.
    let callee = node.children().find(|c| {
        let k = c.kind();
        let k: &str = k.as_ref();
        c.is_named() && k != "call_suffix" && k != "value_arguments"
    })?;
    let (name, receiver, kind) = _callee_name(&callee, src)?;
    Some(CallSite {
        name,
        receiver,
        line: node.start_pos().line() as u32 + 1,
        kind,
    })
}

fn _callee_name<'a, D: Doc>(
    node: &Node<'a, D>,
    src: &[u8],
) -> Option<(String, Option<String>, CallKind)> {
    let kind = node.kind();
    let kind: &str = kind.as_ref();
    match kind {
        "simple_identifier" => {
            let raw = String::from_utf8_lossy(&src[node.range()]).to_string();
            // A bare TypeName() in Swift is a constructor invocation; we
            // can't be 100% sure from the lexical form, but a leading
            // capital letter is the standard convention.
            let call_kind = if raw.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                CallKind::Construct
            } else {
                CallKind::Call
            };
            Some((raw, None, call_kind))
        }
        "navigation_expression" => {
            // First named child is the receiver; the `navigation_suffix`
            // child carries the member name as a simple_identifier.
            let mut iter = node.children().filter(|c| c.is_named());
            let receiver_node = iter.next()?;
            let mut name = None;
            for c in iter {
                if c.kind() == "navigation_suffix" {
                    for cc in c.children() {
                        if cc.is_named() && cc.kind() == "simple_identifier" {
                            name = Some(String::from_utf8_lossy(&src[cc.range()]).to_string());
                            break;
                        }
                    }
                }
            }
            let name = name?;
            let recv = collapse_ws(&String::from_utf8_lossy(&src[receiver_node.range()]));
            let call_kind = if recv == "super" {
                CallKind::Super
            } else {
                CallKind::Call
            };
            Some((name, Some(recv), call_kind))
        }
        _ => {
            let raw = String::from_utf8_lossy(&src[node.range()]).to_string();
            let trimmed = raw
                .split(['<', '('])
                .next()
                .unwrap_or(&raw)
                .trim()
                .to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some((trimmed, None, CallKind::Call))
            }
        }
    }
}
