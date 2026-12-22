struct Order {
    item: Option<String>,
    count: u32,
}
fn describe(order: Order) -> Result<String, String> {
    let Some(item) = order.item else {
        return Err(format!("order for {} without item", order.count));
    };
    let Order { count, .. } = order else { unreachable!() };
    Ok(format!("{count} x {item}"))
}
fn main() {
    let order = Order { item: Some(String::from("pen")), count: 3 };
    match describe(order) {
        Ok(text) => println!("{text}"),
        Err(problem) => println!("error: {problem}"),
    }
}
