fn read(x: &mut usize) -> &usize {
    x
}
fn run(add: bool) {
    let mut n = 3;
    let r = read(&mut n);
    let mut seen = Vec::new();
    if add {
        seen.push(r);
    }
    assert_eq!(seen.len(), usize::from(add));
    if add {
        assert_eq!(*seen[0], 3);
    }
    n = 4;
    assert_eq!(n, 4);
}
fn main() {
    run(false);
    run(true);
}
