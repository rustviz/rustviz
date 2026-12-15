fn guaranteed() -> Result<String, String> {
    Err(String::from("yes"))
}
fn main() {
    let r = (guaranteed(), String::new());
    assert_eq!(r.0.unwrap_err(), "yes");
    assert!(r.1.is_empty());
}
