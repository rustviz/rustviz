fn main() {
    let rain = vec![1, 0, 4, 2, 2];
    let mut wettest = 0;
    for week in rain.chunks(2) {
        let total: i32 = week.iter().sum();
        if total <= wettest {
            continue;
        }
        wettest = total;
    }
    println!("{wettest} of {}", rain.len());
}
