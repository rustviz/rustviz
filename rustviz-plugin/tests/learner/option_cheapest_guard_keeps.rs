struct Offer {
    shop: String,
    price: u32,
}

fn cheapest(offers: &[Offer]) -> Option<&Offer> {
    let mut best: Option<&Offer> = None;
    for offer in offers {
        match best {
            Some(b) if b.price <= offer.price => {}
            _ => best = Some(offer),
        }
    }
    best
}

fn main() {
    let mut offers = vec![Offer { shop: String::from("north"), price: 9 }];
    offers.push(Offer { shop: String::from("south"), price: 7 });
    let Some(best) = cheapest(&offers) else {
        return;
    };
    println!("{} for {}", best.shop, best.price);
    offers[1].price += 5;
    println!("{}", offers[1].price);
}
