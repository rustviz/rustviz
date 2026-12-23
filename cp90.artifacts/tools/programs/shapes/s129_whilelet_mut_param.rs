fn drain_into(from: &mut Vec<i32>, to: &mut Vec<i32>) {
    while let Some(number) = from.pop() {
        to.push(number);
    }
    from.push(0);
    println!("{} moved", to.len());
}

fn both(a: &mut Vec<i32>, b: &mut Vec<i32>) {
    drain_into(a, b);
    a.clear();
}
