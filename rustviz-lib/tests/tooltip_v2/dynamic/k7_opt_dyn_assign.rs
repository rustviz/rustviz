trait Shape { fn area(&self) -> f64; }
struct Sq(f64);
impl Shape for Sq { fn area(&self) -> f64 { self.0 } }
fn main() {
    let sq = Sq(2.0);
    let mut r: Option<&dyn Shape> = None;
    r = Some(&sq);
    if let Some(b) = r { println!("{}", b.area()); }
}
