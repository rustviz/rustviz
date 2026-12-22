fn main() {
    let bids = vec!["ann", "raj"];
    let mut chosen = "nobody";
    for name in &bids {
        chosen = *name;
    }
    println!("{chosen}");
}
