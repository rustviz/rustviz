fn main() {
    let mut totals = [10, 20, 30, 40];
    let (first, second) = totals.split_at_mut(2);
    for i in 0..first.len() {
        if second[i] > 35 {
            break;
        }
        first[i] += second[i];
        second[i] = 0;
    }
    println!("{first:?} {second:?}");
    totals[3] += 1;
    println!("{totals:?}");
}
