fn f(k: u8) {
    let t = (String::new(), String::new(), String::new());
    match k {
        0 => drop(t.0),
        1 => drop(t.1),
        2 => drop(t.2),
        _ => {}
    }
}
fn main() { f(0); }
