// shape: shadowing: a shadowed name reused as a call argument twice.
// Found by ver13 (probes/shapes/s03_shadow_reuse_call.rs); class CR11.
fn shout(s: String) -> String {
    s.to_uppercase()
}

fn main() {
    let s = String::from("hi");
    let s = shout(s);
    let n = s.len();
    let s = shout(s);
    println!("{s} {n}");
}
