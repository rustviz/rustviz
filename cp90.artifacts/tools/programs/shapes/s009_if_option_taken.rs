fn main() {
    let mut coupon = Some(String::from("SAVE10"));
    let total = 120;
    if total > 100 {
        let code = coupon.take();
        println!("used {code:?}");
    }
    println!("left: {coupon:?}");
}
