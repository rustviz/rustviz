// shape: patterns: nested enum payloads Option<Result<..>> matched by ref.
// Found by crtri (probes/src/n18_nested_enum.rs); class CR33.
fn main() {
    let o: Option<Result<String, ()>> = Some(Ok(String::from("a")));
    if let Some(Ok(ref s)) = o {
        println!("{}", s.len());
    }
    let p: Result<Option<String>, Option<String>> = Ok(Some(String::from("b")));
    match &p {
        Ok(Some(s)) => println!("{}", s.len()),
        Err(Some(s)) => println!("{}", s.len()),
        _ => {}
    }
}
