// shape: patterns: match on s.as_str() with a string-literal arm that moves s.
// Found by crtri (probes/src/p01_strlit_arm.rs); class CR16.
fn main() {
    let s = String::from("say \"hi\"");
    let n = match s.as_str() {
        "a\"b" => { let t = s; t.len() }
        _ => 0,
    };
    println!("{} {}", n, "q\"uote");
}
