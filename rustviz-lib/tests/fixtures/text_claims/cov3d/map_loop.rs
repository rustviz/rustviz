fn main() {
    let mut current = Some(String::from("a"));
    let mut out = Vec::new();
    loop {
        let n = current.map(|s| s.len());
        out.push(n);
        if n.is_none() {
            break;
        }
        current = None;
    }
    assert_eq!(out, [Some(1), None]);
}
