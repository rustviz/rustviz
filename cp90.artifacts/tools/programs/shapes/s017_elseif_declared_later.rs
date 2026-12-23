fn ticket_price(age: u32) -> u32 {
    let price;
    if age < 6 {
        price = 0;
    } else if age < 18 {
        price = 5;
    } else {
        price = 12;
    }
    price
}
