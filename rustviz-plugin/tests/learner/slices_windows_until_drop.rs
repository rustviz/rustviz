fn main() {
    let heights = vec![1, 3, 2, 5];
    let mut climbs = 0;
    for pair in heights.windows(2) {
        if pair[1] < pair[0] {
            break;
        }
        climbs += 1;
    }
    println!("{climbs} of {}", heights.len());
}
