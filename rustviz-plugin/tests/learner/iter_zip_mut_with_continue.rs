fn main() {
    let mut totals = vec![1, 2, 3];
    let bonus = vec![10, 0, 30];
    for (total, extra) in totals.iter_mut().zip(&bonus) {
        if *extra == 0 {
            continue;
        }
        *total += extra;
    }
    let pairs: Vec<(i32, i32)> = totals.into_iter().zip(bonus).collect();
    println!("{:?}", pairs);
}
