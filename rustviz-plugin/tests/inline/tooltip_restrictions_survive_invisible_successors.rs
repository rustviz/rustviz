struct Guard<'a>(&'a mut i32);
impl Drop for Guard<'_> { fn drop(&mut self) { *self.0 += 1; } }
fn work() {}
fn main() {
    let mut x = 0;
    let g = Guard(&mut x);
    println!("{}", g.0);
    loop {
        work();
        // probe
    }
}
