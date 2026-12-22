fn main() {
    let mut shelf = Some(String::from("vase"));
    for item in [String::from("clock"), String::from("book")] {
        let old = shelf.replace(item);
        if let Some(name) = old {
            println!("took {name}");
        }
    }
    println!("{shelf:?}");
}
