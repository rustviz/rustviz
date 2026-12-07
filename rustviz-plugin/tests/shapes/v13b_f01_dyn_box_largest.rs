// shape: smart pointers: &[Box<dyn Trait>] -> &dyn largest, then remove.
// Found by ver13b (probes/fresh/f01_dyn_box_largest.rs).
trait Shape {
    fn area(&self) -> f64;
    fn name(&self) -> String;
}
struct Sq(f64);
struct Named { label: String, side: f64 }
impl Shape for Sq {
    fn area(&self) -> f64 { self.0 * self.0 }
    fn name(&self) -> String { String::from("sq") }
}
impl Shape for Named {
    fn area(&self) -> f64 { self.side * self.side }
    fn name(&self) -> String { self.label.clone() }
}
fn largest(shapes: &[Box<dyn Shape>]) -> &dyn Shape {
    let mut best = &shapes[0];
    for s in shapes {
        if s.area() > best.area() {
            best = s;
        }
    }
    best.as_ref()
}
fn main() {
    let label = String::from("big");
    let mut shapes: Vec<Box<dyn Shape>> = Vec::new();
    shapes.push(Box::new(Sq(2.0)));
    shapes.push(Box::new(Named { label, side: 3.0 }));
    let b = largest(&shapes);
    println!("{} {}", b.name(), b.area());
    let first = shapes.remove(0);
    println!("{} {}", first.name(), shapes.len());
}
