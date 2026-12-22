//! Multiple bindings commit together after a guard. The same
//! rendered arrow can represent one move per pattern alternative.
use super::*;

fn bindings(
    d: &Document<'_>,
    name: &str,
    row: usize,
    later: usize,
    arrows: &[&str],
    variants: usize,
    bypass: bool,
) {
    let dot = format!("{name}@L{row}:dot:static_lend+static_reacquire+move");
    let fail = format!("{name}@L{row}:dot:conditional_release");
    let root = format!("{name}@L{}:dot:branch", row - 1);
    let next = format!("{name}@L{later}:dot:move");
    let count = arrows.len() * variants;
    for (mark, role) in [(&dot, "Move@"), (&dot, "BorrowEnd@"), (&fail, "BorrowEnd@")] {
        let text = port_id(d, mark).attribute("data-rv-effect").unwrap();
        assert_eq!(text.matches(role).count(), count, "{mark} {role}");
    }
    for dest in arrows {
        let arrow = format!("{name}>{dest}@L{row}:arrow:move");
        fork(d, &dot, &fail, &arrow);
        let fx = port_id(d, &arrow).attribute("data-rv-effect").unwrap();
        assert_eq!(fx.matches("Move@").count(), variants);
        for part in fx.split_whitespace() {
            assert!(port_id(d, &dot)
                .attribute("data-rv-effect")
                .unwrap()
                .split_whitespace()
                .any(|s| s == part));
        }
    }
    // An unmentioned field is still borrowed. Its explanation belongs
    // here, with the other guard loan, even after splitting the exits.
    let extra = format!("{name}@L{row}:dot:borrow#occ-");
    assert!(
        !d.descendants()
            .filter_map(|q| q.attribute("data-rv-id"))
            .any(|k| k.starts_with(&extra)),
        "guard caption was split"
    );
    let from = decision_point(d, &root);
    let release = decision_point(d, &fail);
    let other = decision_point(d, &next);
    assert!(
        reaches(d, &dot, release, other),
        "release must reach the fallback"
    );
    assert_eq!(
        reaches(d, &dot, from, other),
        bypass,
        "only an unmatched variant skips the guard"
    );
    if bypass {
        assert!(other.0 - release.0 > 10.);
    }
}

#[test]
fn guarded_ast_variants() {
    inspect_turn(
        "guarded_ast_variants",
        r#"// Num can skip the guard.
enum Ast {
    Add(Box<Ast>, Box<Ast>),
    Sub(Box<Ast>, Box<Ast>),
    Num(i32),
}

fn simplify(node: Ast) -> Ast {
    match node {
        Ast::Add(a, b) | Ast::Sub(a, b) if matches!(*b, Ast::Num(0)) => *a,
        other => other,
    }
}

fn main() {
    let e = Ast::Sub(Box::new(Ast::Num(7)), Box::new(Ast::Num(0)));
    let _ = simplify(e);
}
"#,
        |d| bindings(d, "node", 10, 11, &["a", "b"], 2, true),
    );
}

#[test]
fn guarded_swapped_fields() {
    inspect_turn(
        "guarded_swapped_fields",
        r#"enum E { A(String,String), B(String,String) }
fn f(v: E) {
    match v {
        E::A(x, _) | E::B(_, x) if x.is_empty() => drop(x),
        E::A(a,b) | E::B(b,a) => drop((a,b)),
    }
}
"#,
        |d| bindings(d, "v", 4, 5, &["x"], 2, false),
    );
}

#[test]
fn guarded_list_loop() {
    inspect_turn(
        "guarded_list_loop",
        r#"// Both paths reinitialize cur before another iteration.
enum Chain {
    Link(String, Box<Chain>),
    End,
}

fn count_nonempty(mut cur: Chain) -> usize {
    let mut n = 0;
    loop {
        match cur {
            Chain::Link(s, rest) if s.is_empty() => {
                cur = *rest;
                continue;
            }
            Chain::Link(_s, rest) => {
                n += 1;
                cur = *rest;
            }
            Chain::End => break,
        }
    }
    n
}

fn main() {
    let c = Chain::Link(String::new(), Box::new(Chain::End));
    let _ = count_nonempty(c);
}
"#,
        |d| bindings(d, "cur", 11, 15, &["s", "rest"], 1, false),
    );
}
