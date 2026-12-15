fn widen(x: &i32) -> usize {
    *x as usize
}
fn narrow(n: usize) -> Vec<u8> {
    let mut v = Vec::new();
    v.push(n as u8);
    v
}
fn main() {
    let n = widen(&-1);
    assert_eq!(n, usize::MAX);
    assert_eq!(narrow(n), [255]);
    let convert = |x: &i32| *x as usize;
    assert_eq!(convert(&-1), n);
    let mut out = Vec::new();
    out.push(n as i32);
    assert_eq!(out[0], -1);
    let small = n as i8 as i16;
    assert_eq!(small, -1);
}
