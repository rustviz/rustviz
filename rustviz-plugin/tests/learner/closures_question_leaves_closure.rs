fn main() {
    let menu = vec![("tea", "3"), ("cake", "x")];
    let price_of = |wanted: &str| -> Option<i32> {
        let (_, text) = menu.iter().find(|(name, _)| *name == wanted)?;
        text.parse().ok()
    };
    for item in ["tea", "cake", "soup"] {
        match price_of(item) {
            Some(price) => println!("{item} costs {price}"),
            None => println!("no price for {item}"),
        }
    }
    println!("{} items", menu.len());
}
