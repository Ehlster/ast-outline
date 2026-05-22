//! End-to-end coverage for the Swift adapter against
//! `tests/fixtures/swift_adapter/sample.swift`. Asserts:
//!   1. protocol / struct / class / actor / enum / extension all surface
//!      with the correct native keyword via `native_kind` in digest output.
//!   2. Initializers (`init`), deinitializers (`deinit`), and computed
//!      properties are extracted as Constructor / Destructor / Property.
//!   3. Visibility (`public`, `private`) and modifiers (`static`) ride along.
//!   4. `@available(*, deprecated, …)` marks the type as deprecated.
//!   5. Top-level functions co-exist with type bodies.
//!   6. `implements` traverses Swift inheritance specifiers.

use std::path::PathBuf;
use std::process::Command;

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ast-outline"))
}

const FIXTURE: &str = "tests/fixtures/swift_adapter/sample.swift";

fn run(args: &[&str]) -> String {
    let out = Command::new(bin())
        .args(args)
        .env("NO_COLOR", "1")
        .output()
        .expect("run");
    assert!(out.status.success(), "exit non-zero: {:?}", out);
    String::from_utf8(out.stdout).expect("utf8")
}

#[test]
fn protocol_struct_class_actor_enum_extension_render() {
    let s = run(&["map", FIXTURE]);
    assert!(s.contains("public protocol Priced"), "protocol missing:\n{s}");
    assert!(s.contains("public struct Item: Priced"), "struct missing:\n{s}");
    assert!(s.contains("public class Cart"), "class missing:\n{s}");
    assert!(s.contains("public actor Inventory"), "actor missing:\n{s}");
    assert!(s.contains("public enum Status: String"), "enum missing:\n{s}");
    assert!(s.contains("extension Item"), "extension missing:\n{s}");
}

#[test]
fn init_deinit_and_methods_render() {
    let s = run(&["map", FIXTURE]);
    assert!(
        s.contains("public init(id: String, price: Double)"),
        "init missing:\n{s}"
    );
    assert!(s.contains("deinit"), "deinit missing:\n{s}");
    assert!(
        s.contains("public static func makeSample()"),
        "static func missing:\n{s}"
    );
}

#[test]
fn property_visibility_renders() {
    let s = run(&["map", FIXTURE]);
    assert!(s.contains("public let id: String"), "public let missing:\n{s}");
    assert!(
        s.contains("private var cachedTotal"),
        "private var missing:\n{s}"
    );
}

#[test]
fn enum_cases_render() {
    let s = run(&["map", FIXTURE]);
    assert!(s.contains("case pending"), "enum case missing:\n{s}");
    assert!(
        s.contains("case delivered = \"DONE\""),
        "enum raw value missing:\n{s}"
    );
}

#[test]
fn top_level_function_and_typealias_surface() {
    let s = run(&["map", FIXTURE]);
    assert!(
        s.contains("public func format(amount: Double) -> String"),
        "top-level func missing:\n{s}"
    );
    assert!(
        s.contains("public typealias ItemList = [Item]"),
        "typealias missing:\n{s}"
    );
}

#[test]
fn digest_marks_deprecated_actor_and_extension() {
    let s = run(&["digest", FIXTURE]);
    // `@available(*, deprecated, …)` makes `populate_markers` flag the type.
    assert!(s.contains("[deprecated]"), "deprecated tag missing:\n{s}");
    // native_kind drives the keyword shown in digest.
    assert!(s.contains("actor Inventory"), "actor keyword missing:\n{s}");
    assert!(s.contains("extension Item"), "extension keyword missing:\n{s}");
    assert!(s.contains("protocol Priced"), "protocol keyword missing:\n{s}");
}

#[test]
fn show_extracts_method_source() {
    let s = run(&["show", FIXTURE, "Item.describe"]);
    assert!(
        s.contains("public func describe() -> String"),
        "show didn't return describe body:\n{s}"
    );
    assert!(s.contains("return \"Item("), "show body truncated:\n{s}");
}

#[test]
fn implements_traverses_protocol_conformance() {
    let s = run(&["implements", "Priced", "tests/fixtures/swift_adapter/"]);
    assert!(
        s.contains("Item") && s.contains("sample.swift"),
        "implements missed Item:\n{s}"
    );
}
