fn pricing(member: bool, percent: u32) -> Box<dyn Fn(u32) -> u32> {
    if member {
        Box::new(move |price| price - price * percent / 100)
    } else {
        Box::new(|price| price)
    }
}

fn main() {
    let percent = 20;
    let member_price = pricing(true, percent);
    let guest_price = pricing(false, percent);
    let coat = 50;
    println!("{} or {}", member_price(coat), guest_price(coat));
}
