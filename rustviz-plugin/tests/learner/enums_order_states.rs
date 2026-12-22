#[derive(Debug)]
enum Order {
    New(String),
    Paid { item: String, cents: u32 },
    Failed,
}
impl Order {
    fn pay(self, cents: u32) -> Order {
        match self {
            Order::New(item) if cents > 0 => Order::Paid { item, cents },
            Order::New(_) => Order::Failed,
            other => other,
        }
    }
}
fn main() {
    let order = Order::New(String::from("lamp"));
    let order = order.pay(500);
    println!("{order:?}");
    let again = order.pay(1);
    println!("{again:?}");
}
