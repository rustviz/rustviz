trait Shape { fn area(&self) -> f64; }
struct Sq(f64);
impl Shape for Sq { fn area(&self) -> f64 { self.0 } }
fn total(list: &[Box<dyn Shape>]) {
    for c in list {
        match c.area() {
            k if c.area() > k => println!("big"),
            _ => println!("small"),
        }
    }
}
fn main() { total(&[]); }
