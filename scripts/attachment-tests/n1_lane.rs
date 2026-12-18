fn main() {
    let v = vec![1, 2];
    match v.len() {
        0 => {
            'b: {
                if v.is_empty() { break 'b; }
                println!("x");
            }
        }
        _ => {
            let w = v;
            println!("{}", w.len());
        }
    }
}
