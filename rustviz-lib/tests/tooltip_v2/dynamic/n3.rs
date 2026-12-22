trait Shape { fn area(&self) -> f64; }
struct Sq(f64);
impl Shape for Sq { fn area(&self) -> f64 { self.0 } }
fn main() {
    let s = Sq(1.0);
    let c: &dyn Shape = &s;
    let n = 3;
    match n {
        k if c.area() > 2.0 => println!("big {}", k),
        _ => println!("small"),
    }
}
