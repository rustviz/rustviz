fn count_rises(depths: &[u32]) -> usize {
    let mut rises = 0;
    for pair in depths.windows(2) {
        if pair[1] <= pair[0] {
            continue;
        }
        rises += 1;
    }
    rises
}

fn main() {
    let mut depths = vec![5, 7, 6, 9];
    let rises = count_rises(&depths);
    println!("{rises} rises");
    let steepest = depths.windows(2).max_by_key(|w| w[1] - w[0].min(w[1]));
    if let Some(pair) = steepest {
        println!("{} -> {}", pair[0], pair[1]);
    }
    depths.push(12);
}
