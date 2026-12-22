fn main() {
    let mut stack = vec![1, 2, 3];
    let top = stack.last().copied();
    if let Some(value) = top {
        stack.push(value * 2);
    }
    if let Some(value) = stack.last_mut() {
        *value += 1;
    }
    let removed = stack.pop();
    println!("{:?} {:?}", removed, stack);
}
