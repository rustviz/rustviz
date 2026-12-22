fn main() {
    let mut current = vec![1];
    let mut next = Vec::new();
    for _ in 0..3 {
        next.push(1);
        for pair in current.windows(2) {
            next.push(pair[0] + pair[1]);
        }
        next.push(1);
        std::mem::swap(&mut current, &mut next);
        next.clear();
    }
    println!("{current:?}");
    println!("{}", next.len());
}
