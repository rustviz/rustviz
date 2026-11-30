fn main() {
    let s = String::from("abc");
    let o = Some(String::from("hi"));
    if s.len() > 1 && let Some(x2) = &o && x2.len() > 1 { let Some(x3) = o else { return; }; }
}
