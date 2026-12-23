fn scan(a: &mut String, b: &String) -> usize {
    let mut cur: &str = a.as_str();
    let mut total = 0;
    for i in 0..3 {
        total += cur.len();
        if i == 0 {
            cur = b.as_str();
            continue;
        }
    }
    a.push('!');
    total
}
