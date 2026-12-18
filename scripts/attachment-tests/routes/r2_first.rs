fn find(n: usize) -> usize {
    let mut i = 0;
    let result = loop {
        i += 1;
        let tmp = String::from("x");
        if i > n {
            break Some(i);
        }
        drop(tmp);
    };
    result.unwrap()
}
fn main() {let _ = find(3);}
