fn main() {
    let a = String::from("a");
    let b = String::from("bb");
    let pick = if a.len() > b.len() { Some(&a) } else { Some(&b) };
    println!("{pick:?}");
    drop(a);
    println!("done");
}
