fn price(text: &str) -> Option<usize> {
    text.find('a')
}
fn shop(names: &[&str]) -> Option<Vec<String>> {
    let mut cart = Vec::new();
    for name in names {
        let cost = price(name)?;
        if cost > 5 {
            break;
        }
        cart.push(name.to_string());
    }
    Some(cart)
}
fn main() {
    println!("{:?}", shop(&["pear", "apple"]));
}
