fn main() {
    let o = Some((String::from("a"), String::from("b")));
    if let Some((x, y)) = o {
        println!("{} {}", x, y);
    }
}
