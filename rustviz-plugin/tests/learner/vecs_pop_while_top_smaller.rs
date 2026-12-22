fn main() {
    let heights = [5, 3, 4, 1, 6];
    let mut stack: Vec<i32> = Vec::new();
    for h in heights {
        while let Some(top) = stack.last() {
            if *top >= h {
                break;
            }
            stack.pop();
        }
        stack.push(h);
    }
    println!("{stack:?}");
}
