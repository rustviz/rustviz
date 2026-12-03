// End occurrences: shared/mutable handoffs, same-row sibling paths, and
// a region restriction that survives an earlier holder's last actual use.
fn shared() {
    let mut text = String::from("shared");
    let r = &text;
    let q = r;
    println!("{q}");
    text.push('!');
}

fn mutable() {
    let mut text = String::from("mutable");
    let r = &mut text;
    let q = r;
    q.push('!');
    text.push('?');
}

fn sibling(flag: bool) {
    let mut text = String::from("sibling");
    let r = &mut text;
    if flag { r.push('a'); } else { let q = r; q.push('b'); }
    text.push('!');
}

fn region_end() {
    let mut a = String::from("a");
    let b = String::from("b");
    let mut r = &a;
    let old = r;
    r = &b;
    println!("{old}");
    println!("{r}");
    a.push('!');
}

fn returned(x: &str) -> &str {
    let r = x;
    r
}

fn main() {
    shared();
    mutable();
    sibling(true);
    region_end();
    println!("{}", returned("returned"));
}
