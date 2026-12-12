// Minimal `unsafe` block exercising raw-pointer mutation. The
// visitor doesn't have explicit `unsafe`-block or raw-pointer
// awareness; this fixture pins the *current*, known-imperfect
// output so any future change to unsafe handling shows up as a
// regression rather than a silent shift. Today the write `*p = 2`
// reads "*p is assigned a new value", but `let p = &mut x as *mut
// i32` shows only the `&mut x` it's made from, not that p points to x (#194).

fn main() {
    let mut x: i32 = 1;
    let p: *mut i32 = &mut x as *mut i32;
    unsafe {
        *p = 2;
    }
}
