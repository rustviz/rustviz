fn join_boxes(a: Option<Box<String>>, b: Option<Box<String>>) -> Option<String> {
    let left = a?;
    let right = b?;
    Some(format!("{left}-{right}"))
}
