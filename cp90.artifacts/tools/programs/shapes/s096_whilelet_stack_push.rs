fn main() {
    let mut stack = vec![8];
    let mut visited = Vec::new();
    while let Some(number) = stack.pop() {
        if number > 1 {
            stack.push(number / 2);
        }
        visited.push(number);
    }
    println!("{visited:?}");
}
