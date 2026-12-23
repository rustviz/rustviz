fn change(s: &mut String) -> &String {
    if s.is_empty() { s.push_str("abc"); } else { s.clear(); }
    s
}
fn lend(s: &mut String) -> &mut String { s }
fn main() {
    let mut s = String::new();
    'blk: {
        if s.len() > 1 { break 'blk; }
        loop {
            let r = change(&mut s);
            let m2 = lend(&mut s);
            if m2.len() > 2 {
                continue;
            }
            break;
        }
    }
    println!("{s}");
}
