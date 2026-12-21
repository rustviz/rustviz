// shape: shadowing: a loop that moves into a call and reassigns, then a shadowing let.
// Found by ver13 (probes/shapes/s22_shadow_in_loop_call.rs); class CR11, CR24.
fn add_bang(s: String) -> String {
    s + "!"
}

fn main() {
    let mut s = String::from("a");
    for _ in 0..2 {
        let t = s;
        s = add_bang(t);
    }
    let s = s.len();
    println!("{s}");
}
