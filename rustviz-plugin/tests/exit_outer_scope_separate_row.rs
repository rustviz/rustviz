struct S;
impl Drop for S { fn drop(&mut self) { println!("DROP"); } }
fn main() {
    let s = S;
    for i in 0..2 {
        if i == 0 {
            break;
        }
    }
    println!("AFTER LOOP");
    std::hint::black_box(&s);
}
