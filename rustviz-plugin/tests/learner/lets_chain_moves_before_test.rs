fn main() {
    let coupon = Some(String::from("SAVE10"));
    let total = 40;
    if let Some(code) = coupon
        && total > 50
    {
        println!("using {code}");
    } else {
        println!("pay {total}");
    }
    let next = Some(String::from("SAVE20"));
    println!("{next:?}");
}
