fn many(a: Option<usize>, b: Option<()>) -> Option<usize> {
    let value = a?;
    b?;
    b?;
    b?;
    b?;
    b?;
    b?;
    b?;
    b?;
    Some(value)
}
