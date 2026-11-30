fn make() -> String {
    String::from("made")
}

fn main() {
    let s = make();
    let s2 = String::from("x");
    let s3;
    s3 = s;
    if s2.len() > 1 { let vr = vec![s3.as_str(), "ab"]; }
}
