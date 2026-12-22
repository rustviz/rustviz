fn main() {
    let limits = [3, 10];
    let mut report = Vec::new();
    for limit in limits {
        let mut word = String::from("a");
        let grown = loop {
            if word.len() * 2 > limit {
                break word;
            }
            word = word.repeat(2);
        };
        report.push(grown);
    }
    println!("{report:?}");
}
