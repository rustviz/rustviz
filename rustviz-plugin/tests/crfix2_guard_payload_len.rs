// CR25 (crfix2): in the guard `Some(s) if s.len() > 3`, s refers to o's
// `Some` payload (MIR's guard reference `&((o as Some).0)`), so what is
// passed to len is a reference to that payload, not o.
fn main() {
    let o = Some(String::from("a"));
    let r = match o {
        Some(s) if s.len() > 3 => s,
        Some(s) => s + "!",
        None => String::new(),
    };
    println!("{}", r);
}
