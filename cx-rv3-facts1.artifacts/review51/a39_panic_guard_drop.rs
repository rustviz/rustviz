struct G<'a>(&'a mut i32);
impl Drop for G<'_> { fn drop(&mut self) { *self.0 += 1; } }
fn main() {
    let mut x = 0;
    {
        let g = G(&mut x);
        let _ = &g;
    }
    x += 1;
    println!("{}", x);
}
