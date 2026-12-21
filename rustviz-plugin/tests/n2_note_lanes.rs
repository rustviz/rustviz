// N2: the notes a figure owes where it draws less than what runs. Each
// claim is checked against MIR (`-Zdump-mir`) and a runtime witness.

// The `let … else` binding exists only on the path where the pattern
// matched; the `else` block's move of `keep` happens only on the path
// that diverges.
fn let_else_paths(o: Option<String>, keep: String) -> String {
    let Some(x) = o else {
        drop(keep);
        return String::new();
    };
    println!("{}", keep);
    x
}

// `if true` never takes its `else`: its assignment never runs, and its
// inner `if`'s join is reached only on the checked path.
fn checked_join(mut s: String, write: bool) {
    let old = s;
    if true {
    } else {
        if write {
            s = String::from("replacement");
        }
    }
    drop(old);
}

// A guard that always fails: the guard runs (x is bound for it), its
// arm's body never does, so s isn't moved at runtime.
fn guard_fails(n: i32, s: String) {
    match n {
        x if false => {
            drop(s);
        }
        _ => println!("{}", n),
    }
}

// The outer `loop` always leaves on its first pass; the `for` inside it
// can go round.
fn nested_loops(v: Vec<String>) {
    loop {
        for s in &v {
            println!("{}", s);
        }
        break;
    }
}

// An arm after one whose pattern always matches never runs (rustc warns
// `unreachable_patterns`); n's and k's strokes run beside it.
fn shadowed_arm(n: u8) {
    let k = n;
    match k {
        _ => {}
        1 => {
            let t = String::new();
            drop(t);
        }
    }
}

// Code that never runs beside no drawn column: its note is in the margin.
fn nothing_beside() {
    if true {
    } else {
        let b = Box::new(1);
        drop(b);
    }
}
