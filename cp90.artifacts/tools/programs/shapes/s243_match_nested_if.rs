fn price(kind: char, mut list: Vec<u32>, sale: bool) -> Vec<u32> {
    match kind {
        'a' => {
            if sale {
                list.push(5);
            } else {
                list.push(10);
            }
        }
        'b' => list.clear(),
        _ => println!("unknown {kind}"),
    }
    list.push(0);
    list
}
