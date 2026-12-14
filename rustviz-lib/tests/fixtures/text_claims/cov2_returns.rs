pub fn pointer(x: &'static fn(&'static i32)) -> &'static fn(&'static i32) {
    &*x
}
pub fn object(
    x: &'static dyn Fn(&'static i32) -> &'static i32,
) -> &'static dyn Fn(&'static i32) -> &'static i32 {
    &*x
}
pub fn pack(x: &mut i32) -> (&mut i32,) {
    let r = &mut *x;
    let t = (r,);
    t
}
pub fn rep<'a>(mut x: &'a mut i32, y: &'a mut i32) -> (&'a mut i32, i32) {
    (&mut *x, {
        x = y;
        *x
    })
}
pub fn downgrade(x: &mut i32) -> (&i32,) {
    let r = &mut *x;
    let t = (&*r,);
    t
}
