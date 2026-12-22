fn main() {
    let banned = vec![String::from("spam")];
    let label = String::from("mail");
    let allowed = move |word: &str| !banned.iter().any(|b| b == word);
    if allowed("hello") {
        println!("{label} ok");
    }
    let words = ["spam", "eggs"];
    let good: Vec<&&str> = words.iter().filter(|w| allowed(w)).collect();
    println!("{:?}", good);
}
