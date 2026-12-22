fn read(text: &str) -> Option<i32> {
    text.parse().ok()
}

fn total(texts: &[&str]) -> Option<Vec<i32>> {
    let mut seen = Vec::new();
    for text in texts {
        let n = read(text)?;
        if n == 0 {
            break;
        }
        seen.push(n);
    }
    Some(seen)
}

fn main() {
    println!("{:?}", total(&["1", "0"]));
}
