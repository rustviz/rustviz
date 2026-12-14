struct H<'a> { v: &'a i32 }
fn main() {
    let a = 1;
    let b = 2;
    let mut x = H { v: &a };
    let mut y = &b;
    std::mem::swap(&mut x.v, &mut y);
    let r = x.v;
    assert!(std::ptr::eq(r, &b));
}
