//! Repository guards: values that are repeated across manifests and generated files must agree.

use serde_json::Value;
use std::{fs, path::Path};

fn read(path: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn json(path: &str) -> Value {
    serde_json::from_str(&read(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The first quoted string of the first line of text that starts with prefix.
fn quoted(text: &str, prefix: &str) -> String {
    let line = text.lines().find(|l| l.starts_with(prefix)).unwrap_or_else(|| panic!("no line starting with {prefix:?}"));
    line.split('"').nth(1).unwrap_or_else(|| panic!("no quoted value in {line:?}")).to_string()
}

/// ci/tree-sitter-abi.txt pins the ABI. Generation and the CMake default read it; the committed parsers and the npm
/// build scripts repeat it, so a CMake build or npm run build never regenerates them with another ABI.
#[test]
fn abi_pin_matches_parsers_and_build_scripts() {
    let abi = read("ci/tree-sitter-abi.txt").trim().to_string();
    for grammar in ["typescript", "tsx"] {
        let define = format!("#define LANGUAGE_VERSION {abi}");
        assert!(read(&format!("{grammar}/src/parser.c")).lines().any(|l| l == define), "{grammar}/src/parser.c is not ABI {abi}");
        let build = json(&format!("{grammar}/package.json"))["scripts"]["build"].as_str().unwrap_or("").to_string();
        assert_eq!(build, format!("tree-sitter generate --abi {abi} --js-runtime native"), "{grammar}/package.json build script differs from the CI recipe");
    }
}

/// Every manifest and the latest CHANGELOG release carry one version (ADR-0001 amendment, Decision 4).
#[test]
fn manifest_versions_agree() {
    let (package, lock) = (json("package.json"), json("package-lock.json"));
    let cargo_lock = read("Cargo.lock");
    let after = cargo_lock.split("name = \"tree-sitter-typescript\"\n").nth(1).expect("Cargo.lock has no tree-sitter-typescript");
    let changelog = read("CHANGELOG.md");
    let heading = changelog.lines().find(|l| l.starts_with("## [") && !l.starts_with("## [Unreleased]")).expect("no release heading");
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let versions = [
        ("package.json", s(&package["version"])),
        ("package-lock.json", s(&lock["version"])),
        ("package-lock.json packages[\"\"]", s(&lock["packages"][""]["version"])),
        ("tree-sitter.json", s(&json("tree-sitter.json")["metadata"]["version"])),
        ("Cargo.toml", quoted(&read("Cargo.toml"), "version = ")),
        ("Cargo.lock", quoted(after, "version = ")),
        ("pyproject.toml", quoted(&read("pyproject.toml"), "version = ")),
        ("CMakeLists.txt", read("CMakeLists.txt").split("VERSION \"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("").to_string()),
        ("common/common.mak", read("common/common.mak").lines().find_map(|l| l.strip_prefix("VERSION := ")).unwrap_or("").to_string()),
        ("CHANGELOG.md", heading.trim_start_matches("## [").split(']').next().unwrap_or("").to_string()),
    ];
    let expected = &versions[0].1;
    assert!(!expected.is_empty() && versions.iter().all(|(_, v)| v == expected), "versions differ: {versions:#?}");
}
