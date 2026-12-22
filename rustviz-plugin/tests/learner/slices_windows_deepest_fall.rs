fn main() {
    let prices = [5, 7, 6, 6, 9, 2];
    let mut falls = [false; 5];
    let mut deepest: Option<&[i32]> = None;
    for (day, pair) in prices.windows(2).enumerate() {
        falls[day] = pair[1] < pair[0];
        if !falls[day] {
            continue;
        }
        deepest = match deepest {
            Some(old) if old[0] - old[1] >= pair[0] - pair[1] => Some(old),
            _ => Some(pair),
        };
    }
    if let Some([from, to]) = deepest {
        println!("from {from} to {to}");
    }
    println!("{falls:?}");
}
