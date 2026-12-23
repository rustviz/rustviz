fn pay(coupon: Option<String>, price: u32) -> u32 {
    if price == 0 {
        return 0;
    }
    if coupon.is_none() {
        println!("no coupon");
        return price;
    }
    let code = coupon.unwrap();
    println!("coupon {code} used");
    price / 2
}
