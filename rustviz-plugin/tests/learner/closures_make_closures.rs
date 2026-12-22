fn main() {
    let currency = String::from("EUR");
    let price_tag = |shop: &'static str| {
        let currency = &currency;
        move |amount: u32| format!("{shop}: {amount} {currency}")
    };
    let bakery = price_tag("bakery");
    println!("{}", bakery(3));
    let florist = price_tag("florist");
    println!("{} / {}", florist(12), bakery(4));
    println!("{currency}");
}
