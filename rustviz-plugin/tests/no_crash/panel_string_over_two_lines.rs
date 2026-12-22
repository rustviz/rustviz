// A string that ends on a later line, with code after it.
fn main() {
    let text = "one
        two"; let name = String::from(text);
    let raw = r#"a "quoted"
        word"#; let kept = name;
    println!("{raw} \
        {kept}");
}
