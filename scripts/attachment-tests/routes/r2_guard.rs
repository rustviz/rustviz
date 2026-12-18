fn test(x: Option<String>, flag: bool) -> usize {
    let v = String::from("side");
    match x {
        Some(s) if flag => { drop(v); s.len() },
        Some(s) => { drop(s); v.len() },
        _ => { drop(v); 0 },
    }
}
fn main() {let _ = test(None,false);}
