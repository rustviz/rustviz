// shape: closures: the fn version of s43 (a ? then Ok(local)).
// Found by ver13 (probes/shapes/s44_fn_q_returns_local.rs); class NC2.
fn parse_one(s: &str) -> Result<Vec<i32>, std::num::ParseIntError> {
    let mut out = Vec::new();
    let n = s.parse::<i32>()?;
    out.push(n);
    Ok(out)
}

fn main() {
    let text = String::from("7");
    let r = parse_one(&text);
    println!("{:?}", r);
}
