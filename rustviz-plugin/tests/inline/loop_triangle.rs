fn main() {
    let limit = 20;
    let mut found = Vec::new();

    'search: for a in 1..limit {
        for b in a..limit {
            for c in b..limit {
                if a * a + b * b == c * c {
                    found.push((a, b, c));
                }
                if found.len() == 3 {
                    break 'search;
                }
            }
        }
    }

    for (a, b, c) in &found {
        println!("{}, {}, {}", a, b, c);
    }
}
