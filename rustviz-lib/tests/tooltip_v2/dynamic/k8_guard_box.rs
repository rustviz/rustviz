trait Shape { fn area(&self) -> f64; }
struct Sq(f64);
impl Shape for Sq { fn area(&self) -> f64 { self.0 } }
fn main() {
    let r: Option<Box<dyn Shape>> = Some(Box::new(Sq(2.0)));
    match r {
        Some(b) if b.area() >= 1.0 => println!("big"),
        _ => println!("small"),
    }
}
