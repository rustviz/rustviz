fn build(n: i32) -> Result<i32, String> {
    if n < 0 {
        return Err(String::from("negative"));
    }
    Ok(n)
}
fn main() {
    {
        let positive = build(3);
        println!("{positive:?}");
    }
    assert_eq!(build(3), Ok(3));
    assert!(build(-7).is_err());
}
