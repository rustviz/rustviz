fn main() {
    let words = vec!["red", "green", "blue"];
    let view = &words;
    let wanted = Some(2);
    if let Some(n) = wanted && view.len() > n {
        println!("more than {n}");
    }
    println!("{}", words[0]);
}
