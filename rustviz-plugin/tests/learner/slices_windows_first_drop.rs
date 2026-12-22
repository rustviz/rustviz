fn first_drop(temps: &[i32], margin: i32) -> Option<&[i32]> {
    for pair in temps.windows(2) {
        let fall = pair[0] - pair[1];
        if fall > margin {
            return Some(pair);
        }
    }
    None
}

fn main() {
    let mut temps = vec![20, 21, 14, 15];
    if let Some(pair) = first_drop(&temps, 3) {
        println!("fell from {} to {}", pair[0], pair[1]);
    }
    temps.reverse();
    println!("{:?}", first_drop(&temps, 10));
}
