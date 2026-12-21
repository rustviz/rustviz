fn read(n: &mut i32) -> &i32 {
    n
}
fn exercise(k: u8) {
    let mut n = 7;
    let r = read(&mut n);
    let mut stored = Vec::new();
    match k {
        4 => stored.push(r),
        _ => assert!(stored.is_empty()),
    }
    assert_eq!(stored.len(), usize::from(k == 4));
}
fn main() {
    exercise(3);
    exercise(4);
}
