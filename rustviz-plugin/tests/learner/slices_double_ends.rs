fn double_ends(values: &mut [i32]) {
    if let [first, .., last] = values {
        *first *= 2;
        *last *= 2;
    } else if let [only] = values {
        *only *= 4;
    }
}

fn main() {
    let mut scores = [3, 5, 7];
    double_ends(&mut scores);
    let [a, middle @ ..] = &scores;
    println!("{a} then {middle:?}");
    scores[1] = 0;
    println!("{scores:?}");
}
