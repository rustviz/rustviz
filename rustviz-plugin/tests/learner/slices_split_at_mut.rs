fn main() {
    let mut scores = [5, 1, 9, 4];
    let (left, right) = scores.split_at_mut(2);
    left[0] += right[0];
    right[1] = 0;
    let sum = left[0] + left[1];
    if sum > 10 {
        right[0] = sum;
    }
    println!("{sum}");
    println!("{:?}", scores);
}
