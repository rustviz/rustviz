fn repoint(a: &String, b: &String, change: bool) -> usize {
    let mut p = a;
    if change { p = b; }
    p.len()
}
fn escape(a: &String) -> usize {
    let mut p = a;
    let r = &mut p;
    std::hint::black_box(r);
    p.len()
}
