struct Offer {
    shop: String,
    price: u32,
}

fn main() {
    let corner = Offer { shop: String::from("Corner Shop"), price: 12 };
    let market = Offer { shop: String::from("Market"), price: 9 };
    let online = Offer { shop: String::from("Online"), price: 11 };

    let mut best = &corner;
    if market.price < best.price {
        best = &market;
    }
    if online.price < best.price {
        best = &online;
    }

    println!("Buy at {} for {}", best.shop, best.price);
    let shops = [corner.shop, market.shop, online.shop];
    println!("Compared: {}", shops.join(", "));
}
