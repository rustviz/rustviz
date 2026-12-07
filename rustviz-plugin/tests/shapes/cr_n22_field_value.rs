// shape: fields: struct fields named value / from / name moved out one by one.
// Found by crtri (probes/src/n22_field_value.rs); class CR37.
struct W { value: String, from: String, name: String }
fn main() {
    let w = W { value: String::from("v"), from: String::from("f"), name: String::from("n") };
    let a = w.value;
    let b = w.from;
    let c = w.name;
    println!("{} {} {}", a, b, c);
}
