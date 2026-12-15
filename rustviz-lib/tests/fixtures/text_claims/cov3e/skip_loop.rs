fn read(x: &mut u8) -> &u8 {
    x
}
fn identity(r: &u8) -> &u8 {
    r
}
fn exercise(size: usize) {
    let mut value = 1;
    let r = read(&mut value);
    let mut refs = Vec::new();
    for _ in 0..size {
        refs.push(identity(r));
    }
    assert_eq!(refs.len(), size);
    assert!(refs.iter().all(|t| **t == 1));
}
fn main() {
    exercise(0);
    exercise(2);
}
