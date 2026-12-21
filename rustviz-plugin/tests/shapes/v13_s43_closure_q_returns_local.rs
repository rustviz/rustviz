// shape: closures: a closure that returns a local in Ok after a ?.
// Found by ver13 (probes/shapes/s43_closure_q_returns_local.rs); class NC2.
fn main() {
    let text = String::from("7");
    let parse_one = |s: &str| -> Result<Vec<i32>, std::num::ParseIntError> {
        let mut out = Vec::new();
        let n = s.parse::<i32>()?;
        out.push(n);
        Ok(out)
    };
    let r = parse_one(&text);
    println!("{:?}", r);
}
