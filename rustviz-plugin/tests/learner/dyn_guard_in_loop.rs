trait Shape { fn area(&self) -> f64; }
struct Sq(f64);
impl Shape for Sq { fn area(&self) -> f64 { self.0 } }
fn main() {
    let list: Vec<Box<dyn Shape>> = vec![Box::new(Sq(1.0))];
    let n = 3.0;
    for c in &list {
        match n {
            k if c.area() > k => println!("big {}", k),
            _ => println!("small"),
        }
    }
}
