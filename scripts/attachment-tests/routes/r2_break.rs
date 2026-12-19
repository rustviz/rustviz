fn find(n: usize) -> Option<usize> {
    let mut i = 0;
    loop {
        i += 1;
        let tmp = String::from("x");
        if i == n {
            break Some(i);
        }
        drop(tmp);
        if i > 100 { break None; }
    }
}
fn main() { let _ = find(7); }
