fn main() {
    let mut s = String::from("hi");
    let r = &mut s;
    // probe
    match 0 {
        _ => {},
        _ => { let _ = r.len(); }
    }
}
