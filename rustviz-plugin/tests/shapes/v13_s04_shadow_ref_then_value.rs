// shape: shadowing: a name shadowed by a reference to itself, then by a clone.
// Found by ver13 (probes/shapes/s04_shadow_ref_then_value.rs); class CR11.
fn main() {
    let name = String::from("ferris");
    let name = &name;
    let len = name.len();
    let name = name.clone();
    println!("{name} {len}");
}
