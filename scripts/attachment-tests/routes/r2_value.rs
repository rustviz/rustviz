fn find(n: usize) -> Option<usize> {
    let mut i = 0;
    let result = loop {
        if i == 100 { break None; }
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
