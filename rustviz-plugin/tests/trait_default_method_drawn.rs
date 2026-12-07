// crfix1 CR17: a trait's provided (default) method has a body, so it is
// drawn like any other fn (it used to be skipped: only impl items and
// free fns were drawn).
trait Greet {
    fn name(&self) -> String;
    fn greet(&self) -> String { let n = self.name(); n + "!" }
}
struct P(String);
impl Greet for P { fn name(&self) -> String { self.0.clone() } }
fn main() {
    let p = P(String::from("a"));
    let g = p.greet();
    println!("{}", g);
}
