fn price(name: &str) -> Option<usize> {
    name.find('a')
}

fn shop(names: &[&str]) -> Option<Vec<String>> {
    let mut cart = Vec::new();
    for name in names {
        let cost = price(name)?;
        if cost > 5 {
            continue;
        }
        cart.push(name.to_string());
    }
    Some(cart)
}

fn main() {
    println!("{:?}", shop(&["pear", "apple"]));
}
