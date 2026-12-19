fn main() {
    let x = String::from("inside");
    let a = vec![String::from("first")].insert(0, x);
    let mut v = Vec::new();
    dbg!(&mut v).insert(0, String::from("second"));
    println!("{a:?} {v:?}");
}
