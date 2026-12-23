fn stop(a: Option<i32>, b: Option<i32>) -> Option<i32> {
    let x = match a {
        Some(n) => n,
        None => return None,
    };
    let y = b?;
    Some(x + y)
}
