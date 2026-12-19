struct Arg(String);
struct Sink;
trait Emit {
    fn take(&mut self, _: i32, _: Arg);
}
impl Emit for Sink {
    fn take(&mut self, _: i32, _: Arg) {}
}
fn send(s: &mut dyn Emit) {
    let first = String::from("a");
    s.take(1, Arg(first));
    let v = String::from("b");
    Emit::take(s, 2, Arg(v));
}
fn main() { send(&mut Sink); }
