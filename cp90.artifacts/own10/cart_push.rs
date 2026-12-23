struct Item {
    name: String,
    price: u32,
}

fn total(items: &Vec<Item>) -> u32 {
    let mut sum = 0;
    for item in items {
        sum += item.price;
    }
    sum
}

fn parse(lines: &[&str]) -> Result<Vec<(String, u32)>, std::num::ParseIntError> {
    let mut out = Vec::new();
    for line in lines {
        let price = line.split(' ').last().map(|p| p.parse::<u32>()).unwrap_or(Ok(0))?;
        out.push((line.to_string(), price));
    }
    Ok(out)
}

fn main() {
    let mut cart: Vec<Item> = Vec::new();
    let name = String::from("tea");
    cart.push(Item { name, price: 3 });
    cart.push(Item { name: "milk".to_string(), price: 2 });
    println!("{} {}", total(&cart), cart[0].name);
    println!("{:?}", parse(&["a 1", "b x"]));
}
