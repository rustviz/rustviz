enum Order {
    Cart(Vec<String>),
    Paid(Vec<String>),
    Shipped,
}
fn advance(order: Order) -> Order {
    match order {
        Order::Cart(items) if items.is_empty() => Order::Cart(items),
        Order::Cart(items) => Order::Paid(items),
        Order::Paid(items) => {
            println!("shipping {}", items.len());
            Order::Shipped
        }
        Order::Shipped => order,
    }
}
fn main() {
    let mut order = Order::Cart(vec![String::from("book")]);
    order = advance(order);
    order = advance(order);
    println!("{}", matches!(order, Order::Shipped));
}
