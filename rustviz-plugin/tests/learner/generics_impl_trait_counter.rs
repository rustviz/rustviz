fn describe(item: impl std::fmt::Display, times: usize) -> String {
    let mut text = String::new();
    for i in 0..times {
        if i > 0 {
            text.push('-');
        }
        text += &item.to_string();
    }
    text
}

fn evens(limit: u32) -> impl Iterator<Item = u32> {
    (0..limit).filter(|n| n % 2 == 0)
}

fn main() {
    let word = String::from("ho");
    let line = describe(&word, 3);
    let total: u32 = evens(7).sum();
    println!("{} {} {}", word, line, total);
}
