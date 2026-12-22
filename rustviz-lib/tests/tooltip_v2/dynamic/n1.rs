trait Shape { fn area(&self) -> f64; }
struct Sq(f64);
impl Shape for Sq { fn area(&self) -> f64 { self.0 } }
fn main() {
    let a: Option<&dyn Shape> = Some(&Sq(2.0));
    let c: Box<dyn Shape> = Box::new(Sq(1.0));
    match a {
        Some(b) if b.area() >= c.area() => println!("big"),
        _ => println!("small"),
    }
}
