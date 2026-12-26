// Both sources and both destinations have a dot on the same row.
// A check between rows alone cannot see the two alternatives reverse.
fn payload(s: Result<String, String>) -> String {
    match s {
        Ok(x) if !x.is_empty() => x,
        Err(mut x) | Ok(mut x) => {
            x.push('!');
            x
        }
    }
}
