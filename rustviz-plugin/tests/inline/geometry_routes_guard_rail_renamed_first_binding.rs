// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for maybe in items {
        let wort = match &maybe {
            Some(wort) if wort.len() < 3 => continue,
            Some(wort) if wort.len() > 4 => wort.clone(),
            Some(_) => continue,
            None => continue,
        };
        out.push(wort);
    }
    out
}

fn main() {
    let _ = collect_long(vec![Some(String::from("a")), Some(String::from("abcd"))]);
}
