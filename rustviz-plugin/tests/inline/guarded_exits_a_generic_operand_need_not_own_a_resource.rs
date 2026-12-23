fn pair<T>(a: Option<T>, b: Option<T>) -> Option<(T,T)> {
    let left = a?;
    let right = b?;
    Some((left, right))
}
