fn main() {
    let v = vec![1, 2];
    let n = match v.len() {
        0 => loop {
            if v.is_empty() { break 1; }
            break 2;
        },
        _ => {
            let w = v;
            w.len()
        }
    };
    println!("{n}");
}
