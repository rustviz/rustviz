fn main() {
    let bids = vec![("ann", 10), ("raj", 25), ("mia", 40)];
    let budget = 30;
    let (bidder, price) = loop {
        let mut chosen = ("nobody", 0);
        for bid in &bids {
            match bid {
                (_, amount) if *amount > budget => break,
                (name, amount) => chosen = (*name, *amount),
            }
        }
        break chosen;
    };
    println!("{bidder} pays {price}");
}
