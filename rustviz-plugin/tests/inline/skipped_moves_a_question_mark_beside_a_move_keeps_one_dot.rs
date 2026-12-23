fn run(x: Option<i32>, y: Option<String>) -> Option<(i32, String)> {
    let p = (x?, y?);
    Some(p)
}
