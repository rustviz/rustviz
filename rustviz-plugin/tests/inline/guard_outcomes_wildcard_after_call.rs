fn f(a: String, b: String, k: u8) -> usize {
    let chosen = match k {
        0 => &b[..],
        1 if b.is_empty() => {
            &a[1..]
        }
        _ => &a[..],
    };
    chosen.len()
}
fn separate(a: &String) -> usize {
    a.len() + a.len()
}
