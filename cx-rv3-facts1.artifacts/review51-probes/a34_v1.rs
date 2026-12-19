fn main() {
    let mut total = 0;
    let mut prev: Option<&String> = None;
    'outer: for i in 0..3 {
        let a = String::from("a");
        if let Some(p) = prev { println!("{}", p); }
        prev = Some(&a);
        for j in 0..3 {
            let b = String::from("b");
            if i * j == 2 { break 'outer; }
            total += b.len() + a.len();
        }
    }
    println!("{}", total);
}
