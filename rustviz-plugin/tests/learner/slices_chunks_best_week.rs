fn main() {
    let mut steps = vec![4, 9, 2, 8, 8, 1, 7];
    let mut best: &[u32] = &[];
    let mut most = 0;
    for week in steps.chunks(3) {
        if week.len() < 3 {
            println!("short week {week:?}");
            continue;
        }
        let total: u32 = week.iter().sum();
        if total > most {
            most = total;
            best = week;
        }
    }
    println!("{best:?} with {most}");
    steps.reverse();
    println!("{steps:?}");
}
