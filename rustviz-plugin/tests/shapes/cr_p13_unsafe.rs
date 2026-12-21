// shape: misc: raw-pointer write and a read through (&*q).len() in unsafe blocks (`(*q).len()` of the probe no longer compiles).
// Found by crtri (probes/src/p13_unsafe.rs); class CR13.
fn main() {
    let mut x = 5;
    let p = &mut x as *mut i32;
    unsafe { *p = 6; }
    let s = String::from("a");
    let q = &s as *const String;
    let l = unsafe { (&*q).len() };
    println!("{} {}", x, l);
}
