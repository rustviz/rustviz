// shape: loops: one-line and two-line for loops over &v.
// Found by crtri (probes/src/n19_oneline_loop.rs); class CR34.
fn use_x(x: &String) -> usize { x.len() }
fn main() {
    let v = vec![String::from("a")];
    let s = String::from("s");
    for x in &v { let t = &s; use_x(x); use_x(t); }
    for x in &v {
        use_x(x); }
}
