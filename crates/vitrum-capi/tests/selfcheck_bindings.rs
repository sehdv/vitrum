//! The kept C header and C# file must match the source. Renew them with
//! `VITRUM_WRITE_BINDINGS=1 cargo test -p vitrum-capi --test selfcheck_bindings`.

use std::fs;
use std::path::{Path, PathBuf};

const RENEW: &str = "VITRUM_WRITE_BINDINGS=1 cargo test -p vitrum-capi --test selfcheck_bindings";
const FIELD_ONLY: [&str; 4] = [
    "VitrumTone",
    "VitrumPattern",
    "VitrumShapeKind",
    "VitrumQuality",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// Every Rust file below `src`, so that a new module cannot be left out.
fn sources() -> Vec<PathBuf> {
    let mut folders = vec![root().join("src")];
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

fn header() -> String {
    let config = cbindgen::Config::from_file(root().join("cbindgen.toml")).unwrap();
    let mut made = Vec::new();
    cbindgen::Builder::new()
        .with_crate(root())
        .with_config(config)
        .generate()
        .unwrap()
        .write(&mut made);
    String::from_utf8(made).unwrap()
}

fn csharp() -> String {
    let made = std::env::temp_dir().join(format!(
        "vitrum-{}-{:?}.g.cs",
        std::process::id(),
        std::thread::current().id()
    ));
    sources()
        .iter()
        .fold(csbindgen::Builder::default(), |builder, file| {
            builder.input_extern_file(file)
        })
        .always_included_types(FIELD_ONLY)
        .csharp_namespace("Vitrum")
        .csharp_class_name("NativeMethods")
        .csharp_dll_name("vitrum_capi")
        .generate_csharp_file(&made)
        .unwrap();
    let text = fs::read_to_string(&made).unwrap();
    fs::remove_file(made).unwrap();
    text
}

/// Fails if the file at `path` is not `made`; with `write` it writes the file instead.
fn keep(path: &Path, made: &str, write: bool) -> Result<(), String> {
    if write {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, lf(made)).unwrap();
        return Ok(());
    }
    match fs::read_to_string(path) {
        Ok(kept) if lf(&kept) == lf(made) => Ok(()),
        _ => Err(format!(
            "{} does not match the source. Renew it with: {RENEW}",
            path.display()
        )),
    }
}

#[test]
fn the_kept_files_match_the_source() {
    let write = std::env::var_os("VITRUM_WRITE_BINDINGS").is_some_and(|v| v == "1");
    let results = [
        keep(&root().join("include/vitrum.h"), &header(), write),
        keep(&root().join("csharp/Vitrum.g.cs"), &csharp(), write),
    ];
    let wrong: Vec<String> = results.into_iter().filter_map(Result::err).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_difference_is_reported_and_line_ends_are_not_one() {
    let dir = std::env::temp_dir().join(format!("vitrum-keep-{}", std::process::id()));
    let path = dir.join("new/file.h");
    for made in [header(), csharp()] {
        let made = lf(&made);
        keep(&path, &made, true).unwrap();
        let cases = [
            (Some(made.clone()), true),
            (Some(made.replace('\n', "\r\n")), true),
            (Some(made.replacen('v', "w", 1)), false),
            (Some(format!("{made}\n")), false),
            (Some(made[..made.len() / 2].to_string()), false),
            (Some(String::new()), false),
            (None, false),
        ];
        for (case, (kept, same)) in cases.into_iter().enumerate() {
            match &kept {
                Some(kept) => fs::write(&path, kept).unwrap(),
                None => fs::remove_file(&path).unwrap(),
            }
            match keep(&path, &made, false) {
                Ok(()) => assert!(same, "case {case} passed"),
                Err(error) => assert!(!same && error.contains(RENEW), "case {case}: {error}"),
            }
        }
        keep(&path, &made, true).unwrap();
        assert_eq!(keep(&path, &made, false), Ok(()));
    }
    fs::remove_dir_all(dir).unwrap();
}

/// The words and marks of `text`, without comments.
fn words(text: &str) -> Vec<String> {
    let mut code = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("/*") {
        code += before;
        rest = after.split_once("*/").unwrap().1;
    }
    code += rest;
    code.lines()
        .map(|line| line.split_once("//").map_or(line, |(code, _)| code))
        .collect::<Vec<_>>()
        .join("\n")
        .split_inclusive(|c: char| !(c.is_alphanumeric() || c == '_'))
        .flat_map(|part| {
            let word = part.trim_end_matches(|c: char| !(c.is_alphanumeric() || c == '_'));
            let mark = part[word.len()..].trim();
            [word.to_string(), mark.to_string()]
        })
        .filter(|w| !w.is_empty())
        .collect()
}

fn prefixed(name: &str) -> bool {
    ["vitrum", "Vitrum", "VITRUM"]
        .iter()
        .any(|p| name.starts_with(p))
}

/// The names `header` declares.
// shortcut: a global variable (`extern const T NAME;`) reads like a struct field and is not
// seen; teach the scan brace depth if the interface ever gets a `pub static`.
fn declared(header: &str) -> Vec<String> {
    let words = words(header);
    let mut names = Vec::new();
    for (i, word) in words.iter().enumerate() {
        let next = |n: usize| words.get(i + n).map_or("", String::as_str);
        if !word.starts_with(|c: char| c.is_alphabetic() || c == '_') && word != "}" {
            continue;
        }
        let name = match word.as_str() {
            // `struct X`, `enum X`, `#define X`
            "struct" | "union" | "enum" | "define" if next(1) != "{" => next(1),
            // `} X;`
            "}" if next(2) == ";" => next(1),
            // a function
            _ if next(1) == "(" && word != "defined" => word,
            // an enum constant: `X = 1,`
            _ if next(1) == "=" => word,
            // an enum constant without a value: `{ X,` or `, X,`
            _ if next(1) == "," && i > 0 && ["{", ","].contains(&words[i - 1].as_str()) => word,
            // `typedef uint32_t X;`
            "typedef" if next(3) == ";" => next(2),
            _ => continue,
        };
        names.push(name.to_string());
    }
    names
}

#[test]
fn every_name_the_header_declares_has_the_prefix() {
    let names = declared(&header());
    assert!(names.len() > 60, "only {} names found", names.len());
    let bare: Vec<&String> = names.iter().filter(|n| !prefixed(n)).collect();
    assert!(bare.is_empty(), "no prefix: {bare:?}");
}

#[test]
fn the_name_scan_sees_every_kind_of_declaration() {
    let bare = [
        "typedef struct Look {\n  float x;\n} Look;",
        "typedef struct VitrumLook {\n  float x;\n} Look;",
        "struct Engine;",
        "typedef union Look {\n  float x;\n} VitrumLook;",
        "enum Tone\n#ifdef __cplusplus\n  : uint32_t\n#endif\n {\n  VITRUM_A = 0,\n};",
        "enum VitrumTone {\n  Ok = 0,\n};",
        "enum VitrumTone {\n  Ok,\n};",
        "enum VitrumTone {\n  VITRUM_A,\n  /** doc */\n  Ok,\n};",
        "typedef uint32_t Tone;",
        "#define MAX_LENSES 16",
        "static const uint32_t MAX = 16;",
        "void detach(void);",
        "uint32_t\ncount(uint32_t index);",
    ];
    for case in bare {
        for case in [case.to_string(), case.replace('\n', "\r\n")] {
            let names = declared(&case);
            assert!(names.iter().any(|n| !prefixed(n)), "missed in {case:?}");
        }
    }
    let fine = [
        "typedef struct VitrumA {\n  uint32_t size;\n  float tint[3];\n} VitrumA;",
        "typedef struct VitrumEngine VitrumEngine;",
        "enum VitrumE\n#if defined(__cplusplus) || __STDC_VERSION__ >= 202311L\n  : int32_t\n#endif // defined(x)\n {\n  VITRUM_E_A = 0,\n  VITRUM_E_B,\n};",
        "typedef int32_t VitrumE;",
        "#define VITRUM_X 1",
        "void vitrum_f(float x, float y);\nconst char *vitrum_g(const struct VitrumA *a, uint32_t b);",
        "/* struct Bare; Ok = 1 */\n// void bare(void);\nextern \"C\" {\n}  // extern \"C\"",
    ];
    for case in fine {
        let names = declared(case);
        assert!(names.iter().all(|n| prefixed(n)), "{case:?}: {names:?}");
    }
}

/// The names that follow `marker` at the start of a line in the sources.
fn public(marker: &str) -> Vec<String> {
    sources()
        .iter()
        .flat_map(|file| {
            let source = fs::read_to_string(file).unwrap();
            source
                .lines()
                .filter_map(|line| line.strip_prefix(marker))
                .map(|rest| {
                    rest.chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect()
                })
                .collect::<Vec<String>>()
        })
        .collect()
}

/// Whether the header defines the type `name`, not only uses it.
fn defines(header: &str, name: &str) -> bool {
    words(header)
        .windows(3)
        .any(|w| (w[0] == "struct" || w[0] == "enum") && w[1] == name && w[2] != "*")
}

/// Whether the C# file declares the function `name`.
fn imports(csharp: &str, name: &str) -> bool {
    let call = format!(" {name}(");
    csharp
        .lines()
        .any(|line| line.contains(" static extern ") && line.contains(&call))
}

#[test]
fn both_files_hold_every_public_function_and_type() {
    let (h, cs) = (header(), lf(&csharp()));
    let names = declared(&h);
    let mut functions = public("pub extern \"C\" fn ");
    functions.extend(public("pub unsafe extern \"C\" fn "));
    let mut types = public("pub struct ");
    types.extend(public("pub enum "));
    assert!(functions.len() >= 19 && types.len() >= 11);
    for name in &functions {
        assert!(names.contains(name), "header lacks {name}");
        assert!(imports(&cs, name), "C# lacks {name}");
    }
    for name in &types {
        assert!(defines(&h, name), "header lacks {name}");
        let declared = ["struct", "enum"]
            .iter()
            .any(|kind| cs.contains(&format!(" {kind} {name}\n")));
        assert!(
            declared || cs.contains(&format!(" {name} : ")),
            "C# lacks {name}"
        );
    }
}

#[test]
fn a_mention_is_not_a_declaration() {
    let h = "/** See vitrum_a() and struct VitrumA. */\n// vitrum_a();\nvoid vitrum_b(struct VitrumA *a);";
    assert_eq!(declared(h), ["vitrum_b", "VitrumA"]);
    assert!(!defines(h, "VitrumA"));
    assert!(defines("typedef struct VitrumA VitrumA;", "VitrumA"));
    assert!(!defines("typedef struct VitrumAb {} VitrumAb;", "VitrumA"));
    let cs = "/// calls vitrum_a()\ninternal static extern void vitrum_a_with(uint x);";
    assert!(!imports(cs, "vitrum_a"));
    assert!(imports(cs, "vitrum_a_with"));
}

#[test]
fn both_files_have_the_promised_frame() {
    let (h, cs) = (lf(&header()), lf(&csharp()));
    for part in [
        "#ifndef VITRUM_H\n",
        "#include <stdint.h>",
        "extern \"C\" {",
        "Attaches glass to a window.",
        "typedef struct VitrumEngine VitrumEngine;",
        "VITRUM_RESULT_PANIC = 6",
        "VITRUM_PATTERN_ANTIQUE = 10",
    ] {
        assert!(h.contains(part), "header lacks {part}");
    }
    for part in [
        "namespace Vitrum\n",
        "class NativeMethods",
        "__DllName = \"vitrum_capi\"",
    ] {
        assert!(cs.contains(part), "C# lacks {part}");
    }
    let engine = cs.split_once("struct VitrumEngine").unwrap().1;
    let body = engine.split_once('{').unwrap().1.split_once('}').unwrap().0;
    assert_eq!(body.trim(), "", "C# shows the engine's insides");
}
