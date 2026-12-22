fn main() {
    let mut cart = vec!["milk"];
    let mut add = |item| cart.push(item);
    add("tea");
    add("eggs");
    drop(add);
    cart.sort();
    for item in &cart {
        println!("{item}");
    }
}
