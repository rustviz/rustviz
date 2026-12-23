struct Cart {
    items: Vec<String>,
    open: bool,
}

fn add_item(cart: &mut Cart, item: String) {
    let items = &mut cart.items;
    if items.contains(&item) {
        println!("{} items", items.len());
        return;
    }
    items.push(item);
    cart.open = true;
}
