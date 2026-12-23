// A loop exit during this iteration.
fn find_and_clear(v: &mut Vec<String>) -> usize {
    let mut found_len = 0;
    'outer: for i in 0..v.len() {
        let r: &str = &v[i];
        for ch in r.chars() {
            if ch == 'x' {
                found_len = r.len();
                break 'outer;
            }
        }
    }
    v.clear();
    found_len
}

fn main() {
    let mut v = vec![String::from("ab"), String::from("xy")];
    let _ = find_and_clear(&mut v);
}
