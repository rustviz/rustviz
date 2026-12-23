fn pick(first: String, second: String) -> String {
    if first.is_empty() {
        return second;
    }
    if second.is_empty() {
        return first;
    }
    first + &second
}
