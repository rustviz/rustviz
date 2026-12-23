fn seek(s: &[i32], n: i32) -> Option<usize> {
    let i = s.iter().position(|k| *k == n)?;
    Some(i)
}
fn find_one(s: &[i32]) -> Option<&i32> {
    s.iter().find(|k| **k > 0)
}
