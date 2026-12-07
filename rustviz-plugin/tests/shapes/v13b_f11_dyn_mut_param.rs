// shape: smart pointers: a &mut dyn Trait parameter, then Box<dyn Trait> from the value.
// Found by ver13b (probes/fresh/f11_dyn_mut_param.rs).
trait Counter {
    fn bump(&mut self) -> u32;
}
struct Clicks {
    n: u32,
    log: Vec<String>,
}
impl Counter for Clicks {
    fn bump(&mut self) -> u32 {
        self.n += 1;
        self.log.push(format!("click {}", self.n));
        self.n
    }
}
fn twice(c: &mut dyn Counter) -> u32 {
    c.bump();
    c.bump()
}
fn main() {
    let mut c = Clicks { n: 0, log: Vec::new() };
    let last = twice(&mut c);
    let boxed: Box<dyn Counter> = Box::new(c);
    println!("{last}");
    drop(boxed);
}
