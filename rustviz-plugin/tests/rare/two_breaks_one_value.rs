// Two exits of one loop supply one result. "s gets a String."
// Each source moves on only its own way out.
fn pick(first: bool) {
    let a = String::new();
    let b = String::new();
    let s = loop {
        if first { break a; }
        break b;
    };
    drop(s);
}
fn main() {}
