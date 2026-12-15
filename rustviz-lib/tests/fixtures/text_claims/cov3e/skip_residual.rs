fn read(x: &mut i32) -> &i32 {
    x
}
fn save(v: &mut i32, ok: bool) -> Option<&i32> {
    ok.then_some(read(v))
}
fn exercise(ok: bool, out: &mut usize) -> Option<()> {
    let mut n = 4;
    let mut v = Vec::new();
    v.push(save(&mut n, ok)?);
    *out = v.len();
    assert_eq!(*v[0], 4);
    Some(())
}
fn main() {
    let mut n = 0;
    assert!(exercise(false, &mut n).is_none());
    assert_eq!(n, 0);
    assert!(exercise(true, &mut n).is_some());
    assert_eq!(n, 1);
}
