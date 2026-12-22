enum Order {
    Pending(String),
    Sent,
}

fn cancel(order: Order) -> Option<String> {
    if matches!(order, Order::Sent) {
        return None;
    }
    match order {
        Order::Pending(item) => Some(item),
        Order::Sent => None,
    }
}

fn main() {
    println!("{:?}", cancel(Order::Pending(String::from("tea"))));
    println!("{:?}", cancel(Order::Sent));
}
