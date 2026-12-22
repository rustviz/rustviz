trait Shape { fn area(&self) -> f64; }
struct Sq(f64);
impl Shape for Sq { fn area(&self) -> f64 { self.0 } }
fn main() {
    let list: Vec<Box<dyn Shape>> = vec![Box::new(Sq(1.0))];
    for c in &list {
        if c.area() > 1.0 { println!("big"); }
    }
}
