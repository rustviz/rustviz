fn longest_line(text: &str) -> &str {
    let mut longest = "";
    for line in text.lines() {
        if line.len() > longest.len() {
            longest = line;
        }
    }
    longest
}

fn main() {
    let poem = String::from("The wind\nblows through the trees\nat night");
    let longest = longest_line(&poem);
    println!("longest line: {}", longest);
    println!("it has {} characters", longest.len());
    println!("the poem has {} lines", poem.lines().count());
}
