fn find_one(s: &[i32], min: i32) -> Option<&i32> {
    let found = s.iter().find(|k| {
        let value = **k;
        value >= min
    });
    found
}
fn skip(s: &[i32], stop: bool) -> Option<&i32> {
    s.iter().nth(if stop { return None } else { 1 })
}
