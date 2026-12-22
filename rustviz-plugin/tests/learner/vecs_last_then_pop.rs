fn main() {
    let mut stack = vec![5, 3, 1];
    let limit = 4;
    while let Some(top) = stack.last() {
        if *top > limit {
            println!("stopping at {top}");
            break;
        }
        stack.pop();
    }
    println!("{stack:?}");
}
