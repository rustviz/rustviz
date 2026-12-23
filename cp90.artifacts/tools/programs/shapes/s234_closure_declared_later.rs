fn price_list(prices: Vec<u32>, sale: bool) -> Vec<u32> {
    let rate;
    if sale {
        rate = 2;
    } else {
        rate = 1;
    }
    let list: Vec<u32> = prices.iter().map(|price| price / rate).collect();
    println!("{list:?} from {prices:?}");
    list
}
