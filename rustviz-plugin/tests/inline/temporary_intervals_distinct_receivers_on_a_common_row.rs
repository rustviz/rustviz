fn first_pair(a: &str, b: &str) -> (Option<char>, Option<char>) {
    let left = a.chars().next(); let right = b.chars().next();
    (left, right)
}
