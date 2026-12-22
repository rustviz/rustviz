fn main() {
    let mut o = Some(5);
    let r = o.as_deref_mut_or();
    *r += 1;
    println!("{:?}", o);
}
trait OrFive {
    fn as_deref_mut_or(&mut self) -> &mut i32;
}
impl OrFive for Option<i32> {
    fn as_deref_mut_or(&mut self) -> &mut i32 {
        self.get_or_insert(5)
    }
}
