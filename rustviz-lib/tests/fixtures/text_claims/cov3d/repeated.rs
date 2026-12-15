fn main() {
    let mut x = Some(String::from("x"));
    for pass in 0..2 {
        let y = Some(x.take());
        assert_eq!(y.unwrap().is_some(), pass == 0);
    }
}
