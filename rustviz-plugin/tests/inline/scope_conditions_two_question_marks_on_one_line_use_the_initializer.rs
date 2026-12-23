fn both(a: Option<i32>, b: Option<i32>) -> Option<i32> {
    let x = a?; let y = b?;
    Some(x + y)
}
