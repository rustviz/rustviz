//! Ask the pinned compiler every question on the small example pages.
//! Supply separate modules so every question keeps its own suffix.
use super::{check_insertion, output, trace, Value, EDITION};
use std::{collections::BTreeSet, fmt::Write, path::Path, process::Command};

#[test]
fn two_holes_do_not_unset_the_parent() {
    let src = include_str!("letters.rs");
    // E0594 dates the attempted write. The earlier declaration
    // occurs in rustc's *help* child, outside the main spans.
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("replace_note.rs");
    let mut lines: Vec<_> = src.lines().collect();
    lines.insert(18, "p.note = String::new();");
    std::fs::write(&file, lines.join("\n")).unwrap();
    let reply = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .args([
            EDITION,
            "--emit=metadata",
            "--crate-type=lib",
            "-Awarnings",
            "--error-format=json",
            "--out-dir",
        ])
        .arg(dir.path())
        .arg(file)
        .output()
        .unwrap();
    assert_eq!(reply.status.code(), Some(1));
    let messages = String::from_utf8(reply.stderr).unwrap();
    let errors = messages
        .lines()
        .map(|m| serde_json::from_str::<Value>(m).unwrap())
        .filter(|m| m["code"]["code"] == "E0594")
        .collect::<Vec<_>>();
    assert_eq!(errors.len(), 1, "{messages}");
    assert_eq!(errors[0]["spans"][0]["line_start"], 19);
    assert!(errors[0]["children"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["level"] == "help" && c["spans"][0]["line_start"] == 16));
    check_insertion(src, 13, "let saved = p.note;", true, &[]);
    check_insertion(src, 9, "p.note = String::new();", true, &[]);
    check_insertion(
        src,
        9,
        "p = Letter {name:String::new(), note:String::new()};",
        false,
        &[("E0506", 9, 7)],
    );
    check_insertion(
        src,
        10,
        "p = Letter {name:String::new(), note:String::new()};",
        true,
        &[],
    );
    check_insertion(src, 10, "let saved = &p;", false, &[("E0382", 10, 8)]);
}

struct Question {
    line: usize,
    before_brace: Option<usize>,
    edit: String,
    ok: bool,
}

fn questions(records: &[Value]) -> Vec<Question> {
    let mut questions = vec![];
    for r in records {
        assert_eq!(r["decision"], "Inside", "{}", r["name"]);
        let input = &r["written"];
        assert_eq!(input, &r["lowered"]["Ok"]["input"]);
        let h = &r["values"]["Ok"];
        assert_eq!(h, &r["proof"]["Ok"]["observed"]);
        let names = input["bindings"].as_array().unwrap();
        let binding = |i: usize| names[i]["name"]["spelling"].as_str().unwrap();
        let ty = &input["product"];
        let fields = ty["fields"].as_array().unwrap();
        let member = |i: usize| fields[i]["spelling"].as_str().unwrap();
        let replacement = format!(
            "{} {{ {} }}",
            ty["name"]["spelling"].as_str().unwrap(),
            (0..fields.len())
                .map(|i| format!("{}: String::new()", member(i)))
                .collect::<Vec<_>>()
                .join(", ")
        );
        for gap in h["gaps"].as_array().unwrap() {
            let answers = gap["answers"].as_array().unwrap();
            assert_eq!(
                answers.len(),
                fields.len() + gap["after"].as_u64().unwrap() as usize + 1
            );
            for line in gap["first"].as_u64().unwrap()..=gap["last"].as_u64().unwrap() {
                for a in answers {
                    let (name, rhs) = if let Some(k) = a["place"]["Field"].as_u64() {
                        (
                            format!("{}.{}", binding(0), member(k as usize)),
                            "String::new()",
                        )
                    } else {
                        let i = a["place"]["Root"].as_u64().unwrap() as usize;
                        let rhs = if i == 0 {
                            replacement.as_str()
                        } else if names[i]["ty"] == "Shared" {
                            "&SEPARATE"
                        } else {
                            "String::new()"
                        };
                        (binding(i).to_owned(), rhs)
                    };
                    for (which, edit) in [
                        ("read", format!("let saved = &{name};")),
                        ("mutable", format!("let saved = &mut {name};")),
                        ("take", format!("let saved = {name};")),
                        ("assign", format!("{name} = {rhs};")),
                    ] {
                        questions.push(Question {
                            line: line as usize,
                            before_brace: gap["before_brace"].as_u64().map(|n| n as usize),
                            edit,
                            ok: a[which].as_bool().unwrap(),
                        });
                    }
                }
            }
        }
    }
    questions
}

fn ask(qs: &[(&str, &Question)]) {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("insertion.rs");
    let mut code = String::new();
    let mut ends = vec![];
    let mut count = 0;
    for (i, &(src, q)) in qs.iter().enumerate() {
        let mut body = src.to_owned();
        if let Some(at) = q.before_brace {
            assert_eq!(src.as_bytes()[at], b'}');
            body.insert_str(at, &format!("\n{}\n", q.edit));
        }
        let mut lines = body.lines().collect::<Vec<_>>();
        if q.before_brace.is_none() {
            lines.insert(q.line - 1, q.edit.as_str());
        }
        writeln!(
            code,
            "mod example_{i} {{\n{}\nstatic SEPARATE: String = String::new();\n}}",
            lines.join("\n")
        )
        .unwrap();
        count += lines.len() + 3;
        ends.push(count);
    }
    std::fs::write(&file, code).unwrap();
    let output = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .args([
            EDITION,
            "--emit=metadata",
            "--crate-type=lib",
            "-Awarnings",
            "--error-format=json",
            "-Zmir-opt-level=0",
            "--out-dir",
        ])
        .arg(dir.path())
        .arg(file)
        .output()
        .unwrap();
    let err = String::from_utf8(output.stderr).unwrap();
    let mut failed = BTreeSet::new();
    for message in err.lines() {
        let report: Value = serde_json::from_str(message).unwrap();
        if report["level"] != "error" {
            continue;
        }
        let spans = report["spans"].as_array().unwrap();
        if spans.is_empty() {
            continue;
        }
        let line = spans.iter().find(|s| s["is_primary"] == true).unwrap()["line_start"]
            .as_u64()
            .unwrap() as usize;
        let i = ends.partition_point(|&end| end < line);
        let q = qs[i].1;
        assert!(
            matches!(
                report["code"]["code"].as_str(),
                Some("E0382" | "E0384" | "E0502" | "E0505" | "E0506" | "E0594" | "E0596")
            ),
            "unrelated error for {} on L{}: {}",
            q.edit,
            q.line,
            report["rendered"]
        );
        assert!(
            !q.ok,
            "page allowed {} on L{}, rustc said {}",
            q.edit, q.line, report["rendered"]
        );
        failed.insert(i);
    }
    for (i, &(_, q)) in qs.iter().enumerate() {
        assert_eq!(q.ok, !failed.contains(&i), "{} on line {}", q.edit, q.line);
    }
    assert_eq!(
        output.status.code(),
        Some(if failed.is_empty() { 0 } else { 1 }),
        "{err}"
    );
}

#[test]
fn insert_every_edit_in_the_example_programs() {
    for (stem, src) in [
        ("letters", include_str!("letters.rs")),
        ("lending", include_str!("lending.rs")),
        ("spelling", include_str!("spelling.rs")),
    ] {
        let name = format!("60/{stem}");
        let rows = trace("checked", &name);
        let page = output(
            "page",
            &name,
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("steps/60")
                .join(format!("{stem}.rs")),
        );
        let printed = page["inventory"].as_array().unwrap();
        assert_eq!(printed.len(), rows.len());
        assert!(printed.iter().all(|entry| entry["drawn"] == true));
        let edits = questions(&rows);
        assert!(!edits.is_empty());
        for ok in [true, false] {
            let class: Vec<_> = edits
                .iter()
                .filter(|q| q.ok == ok)
                .map(|q| (src, q))
                .collect();
            eprintln!(
                "{stem} {} {}",
                class.len(),
                if ok { "accepted" } else { "refused" }
            );
            for group in class.chunks(40) {
                ask(group);
            }
        }
    }
}

#[test]
fn nearby_programs_keep_the_earlier_lessons() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("nearby.rs");
    std::fs::write(
        &path,
        r#"
#![allow(unused)]
struct Letter { name:String, note:String }
fn whole(p:Letter){ let a=p; }
fn renamed(p:Letter){ let Letter{name:n,..}=p; }
fn explicit_ref(p:Letter){ let Letter{ref name,..}=p; }
fn exclusive(mut p:Letter){ let r=&mut p.name; }
fn mutable_local(p:Letter){ let mut n=p.name; }
fn typed(p:Letter){ let n:String=p.name; }
fn shadow(p:Letter){ let p=p.name; }
fn refill(mut p:Letter){ p.name=String::new(); }
fn extra_argument(p:Letter, n:String){let k=p.note;}
fn two_fields(p:Letter){let Letter{name,note}=p;}
struct Parcel { card:String, address:String, stamp:String }
fn extra_field(p:Parcel){ let n=p.stamp; }
struct Ticket { place:String, seat:String }
impl Drop for Ticket { fn drop(&mut self) {} }
fn own_drop(t:Ticket){let r=&t.place;}
#[repr(C)]
struct Book { title:String, author:String }
fn attribute(b:Book){ let a=b.author; }
fn accepted(p: Letter) { let Letter { note, .. } = p; }
"#,
    )
    .unwrap();
    let records = super::trace_path("checked", "nearby", &path);
    assert_eq!(
        records
            .iter()
            .filter(|r| r["name"] == "whole" && r["decision"] == "Inside")
            .count(),
        1
    );
    let members = records
        .iter()
        .filter(|r| r["written"]["product"].is_object())
        .map(|r| r["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(members, ["accepted"]);
    let page = output("page", "nearby", &path);
    assert_eq!(records.len(), page["inventory"].as_array().unwrap().len());
}

#[test]
fn every_operation_needs_room() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("room_for_fields.rs");
    let fifteen = (1..=15)
        .map(|i| format!("let reader_{i}=&p.name;"))
        .collect::<String>();
    let blank = "\n".repeat(26_000);
    std::fs::write(&path,format!("struct Letter {{ name:String, note:String }}\nfn fits(p:Letter){{{fifteen}}}\nfn crowded(p:Letter){{{fifteen} let last=&p.note;}}\nfn two_lines(p:Letter){{{fifteen}\nlet last=&p.note;}}\nfn too_many_questions(p:Letter){{{blank}}}")).unwrap();
    let records = super::trace_path("membership", "room_for_fields", &path);
    assert_eq!(records[0]["decision"], "Inside");
    assert_eq!(records[1]["decision"], "Crowded");
    assert_eq!(records[1]["transfers"], 17);
    assert_eq!(records[2]["decision"], "Inside");
    assert_eq!(records[3]["decision"], "TooLarge");
    assert_eq!(records[3]["dimension"], "parts");
    let page = output("page", "room_for_fields", &path);
    let drawn = page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["drawn"].as_bool().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(drawn, [true, false, true, false]);
}

#[path = "pairs.rs"]
mod pairs;

#[test]
fn distinguish_the_record_from_its_strings() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("type_names.rs");
    let mut src=String::from("struct String { first: std::string::String, last: std::string::String }\nfn name(p:String) { let last=p.last; }\n");
    for length in [512, 513] {
        let name = format!("Name{}", "s".repeat(length - 4));
        writeln!(src,"struct {name} {{ first:std::string::String, last:std::string::String }}\nfn read_{length}(p:{name}) {{ let n=p.first; }}").unwrap();
    }
    std::fs::write(&file, src).unwrap();
    let rows = super::trace_path("checked", "type_names", &file);
    assert_eq!(rows[0]["written"]["product"]["title"], "crate::String");
    assert_eq!(rows[1]["decision"], "Inside");
    assert_eq!(rows[2]["decision"], "TooLarge");
    assert_eq!(rows[2]["dimension"], "type");
    assert_eq!(rows[2]["measured"], 513);
    let page = output("page", "type_names", &file);
    assert!(page["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("p has type crate::String."));
    assert!(page["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("last has type String."));
}
