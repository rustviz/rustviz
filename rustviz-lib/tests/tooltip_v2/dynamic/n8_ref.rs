trait Shape { fn area(&self) -> f64; }
struct Sq(f64);
impl Shape for Sq { fn area(&self) -> f64 { self.0 } }
fn show(c: &Box<dyn Shape>, n: i32) {
    match n {
        1 if c.area() > 1.0 => println!("big"),
        _ => println!("small"),
    }
}
fn main() { show(&(Box::new(Sq(1.0)) as Box<dyn Shape>), 1); }
