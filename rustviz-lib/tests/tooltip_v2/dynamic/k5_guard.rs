trait Shape { fn area(&self) -> f64; }
struct Sq(f64);
impl Shape for Sq { fn area(&self) -> f64 { self.0 } }
fn main() {
    let sq = Sq(2.0);
    let r: Option<&dyn Shape> = Some(&sq);
    match r {
        Some(b) if b.area() >= 1.0 => println!("big"),
        _ => println!("small"),
    }
}
