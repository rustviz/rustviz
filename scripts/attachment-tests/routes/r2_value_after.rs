fn find(n: usize) -> Option<usize> {
    let mut i = 0;
    if n.checked_sub(1).is_none() { return None }
    let result = loop {
        let tmp = String::from("x");
        if i == n {
            break Some(i);
        }
        drop(tmp);
        i += 1;
    };
    result
}
fn main() { let _ = find(9); }
