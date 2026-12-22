// Fixed error[E0382]: borrow of moved value: `voucher`
fn checkout(price: u32, voucher: Option<String>) -> u32 {
    match voucher {
        Some(code) if code.starts_with("HALF") => price / 2,
        Some(code) => {
            println!("unknown code {code}");
            price
        }
        None => price,
    }
}

fn main() {
    let mut voucher = Some(String::from("HALF-77"));
    let mut paid = 0;
    let mut price = 40;
    while price > 15 {
        paid += checkout(price, voucher.take());
        price -= 15;
    }
    println!("paid {paid}, voucher left: {}", voucher.is_some());
}
