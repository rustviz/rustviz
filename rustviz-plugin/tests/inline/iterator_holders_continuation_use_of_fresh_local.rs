fn f(mut input: Vec<i32>) {
    while let Some(value) = input.pop() {
        let _ = value;
    }
    let count = 5;
    drop(count);
}
