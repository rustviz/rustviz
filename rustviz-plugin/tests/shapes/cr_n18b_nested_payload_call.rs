// shape: patterns: a ref / ref mut binding inside a nested payload passed to a call.
// Found by crtri (probes/src/n18b_nested_payload_call.rs); class CR33.
fn takes(s: &String) -> usize { s.len() }
fn main() {
    let o: Option<Result<String, ()>> = Some(Ok(String::from("a")));
    let n = match o { Some(Ok(ref s)) => takes(s), _ => 0 };
    let mut q: Option<Result<String, ()>> = Some(Ok(String::from("b")));
    if let Some(Ok(ref mut t)) = q { t.push('x'); }
    println!("{} {:?} {:?}", n, o, q);
}
