fn main() {
    let shelves = vec![vec!["cup", "jar"], vec!["key", "map"]];
    let wanted = "key";
    let mut place = None;
    'search: for (row, shelf) in shelves.iter().enumerate() {
        for item in shelf {
            if *item == wanted {
                place = Some((row, item));
                break 'search;
            }
        }
        println!("not on shelf {row}");
    }
    println!("{place:?}");
}
