// shape: smart pointers: Vec<String> moved into a Box<Vec<String>> (generic text in tooltips).
// Found by crtri (probes/src/n21_generic_text.rs); class CR36.
fn main() {
    let v: Vec<String> = Vec::new();
    let w = v;
    let n = if w.len() < 3 { 1 } else { 2 };
    let b: Box<Vec<String>> = Box::new(w);
    println!("{} {}", n, b.len());
}
