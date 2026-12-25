//! Give each production file its own shrinking budget. The two crate
//! boundaries will eventually replace these conservative lexical counts.
use rustc_lexer::{tokenize, FrontmatterAllowed, LiteralKind, TokenKind};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

type Counts = BTreeMap<String, (usize, usize)>;

fn count(source: &str) -> (usize, usize) {
    use TokenKind::*;
    let mut rest = source;
    let tokens: Vec<_> = tokenize(source, FrontmatterAllowed::No)
        .filter_map(|t| {
            let (word, next) = rest.split_at(t.len as usize);
            rest = next;
            (!matches!(
                t.kind,
                Whitespace | LineComment { .. } | BlockComment { .. }
            ))
            .then_some((t.kind, word))
        })
        .collect();
    let (mut compiler, mut prose, mut i) = (0, 0, 0);
    while i < tokens.len() {
        // A test contains both example programs and expected sentences.
        if tokens[i].1 == "#"
            && tokens[i..]
                .iter()
                .take(7)
                .map(|t| t.1)
                .eq(["#", "[", "cfg", "(", "test", ")", "]"])
        {
            i += 7;
            let mut depth = 0;
            while i < tokens.len() {
                let (token, _) = tokens[i];
                i += 1;
                match token {
                    Semi if depth == 0 => break,
                    OpenBrace => depth += 1,
                    CloseBrace => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            continue;
        }
        let (kind, word) = tokens[i];
        i += 1;
        match kind {
            Ident | RawIdent => {
                let name = word.trim_start_matches("r#");
                let path = matches!(name, "hir" | "mir")
                    && tokens[i..].starts_with(&[(Colon, ":"), (Colon, ":")]);
                compiler += usize::from(name == "tcx" || name.starts_with("rustc_") || path);
            }
            // Deliberately include diagnostics, markup and formatting.
            // Reaching a hover through a helper mustn't avoid the count.
            Literal {
                kind:
                    LiteralKind::Str { .. }
                    | LiteralKind::RawStr { .. }
                    | LiteralKind::ByteStr { .. }
                    | LiteralKind::RawByteStr { .. },
                ..
            } if word.contains(' ') || word.contains("\\x20") || word.contains("\\u{20}") => {
                prose += 1
            }
            _ => {}
        }
    }
    (compiler, prose)
}

fn scan(manifest: &Path, dir: &Path, counts: &mut Counts) {
    for item in fs::read_dir(dir).unwrap() {
        let file = item.unwrap().path();
        let path = file.strip_prefix(manifest).unwrap();
        if path.starts_with("src/checker/tests") || path == Path::new("src/checker/tests.rs") {
            continue;
        }
        if file.is_dir() {
            scan(manifest, &file, counts);
            continue;
        }
        if !file.extension().is_some_and(|e| e == "rs") {
            continue;
        }
        let (mut compiler, mut prose) = count(&fs::read_to_string(&file).unwrap());
        if path.starts_with("src/checker") {
            compiler = 0;
        }
        if path.starts_with("words/src") {
            prose = 0;
        }
        counts.insert(path.to_str().unwrap().replace('\\', "/"), (compiler, prose));
    }
}

#[test]
fn rejects_new_files_calls_and_prose() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut counts = Counts::new();
    for root in ["src", "words/src", "page/src"] {
        let dir = manifest.join(root);
        if dir.is_dir() {
            scan(manifest, &dir, &mut counts);
        }
    }
    let mut text = "file\tcompiler\tstrings\n".to_owned();
    let mut errors = Vec::new();
    let limits: Counts = include_str!("limits.tsv")
        .lines()
        .skip(1)
        .map(|s| {
            let mut cols = s.split('\t');
            (
                cols.next().unwrap().to_string(),
                (
                    cols.next().unwrap().parse().unwrap(),
                    cols.next().unwrap().parse().unwrap(),
                ),
            )
        })
        .collect();
    for (file, &(c, s)) in &counts {
        text.push_str(&format!("{file}\t{c}\t{s}\n"));
        match limits.get(file) {
            None => errors.push(format!("new file {file}")),
            Some(&(a, b)) if c > a || s > b => {
                errors.push(format!("{file} compiler {a} -> {c}, strings {b} -> {s}"))
            }
            _ => {}
        }
    }
    // A deleted file has no remaining budget.
    for old in limits.keys() {
        if !counts.contains_key(old) {
            errors.push(format!("remove the obsolete row for {old}"));
        }
    }
    if let Some(out) = std::env::var_os("RV_BOUNDARY_REPORT") {
        fs::write(out, text).unwrap();
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn recognizes_compiler_paths_and_hover_candidates() {
    assert_eq!(
        count(r##"tcx.foo(mir::bar, hir :: value, rustc_middle::ty::Ty); "a b" r#"a b"#"##),
        (4, 2)
    );
    assert_eq!(
        count(
            r#"// "not a sentence" tcx
        #[cfg(test)] mod tests { fn example() { tcx.foo("a b"); } } "tcx"
        /* rustc_driver */ hir::Ty "one two" "#
        ),
        (1, 1)
    );
}

#[path = "surface.rs"]
mod surface;
