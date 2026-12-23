struct Shop {
    items: Vec<String>,
    sold: u32,
}

fn main() {
    let mut shop = Shop { items: vec![String::new()], sold: 0 };
    let desk = &mut shop;
    println!("-");
    let items = &mut desk.items;
    items.push(String::from("nail"));
    items.push(String::from("screw"));
    desk.sold += 2;
    println!("{}", desk.sold);
}
