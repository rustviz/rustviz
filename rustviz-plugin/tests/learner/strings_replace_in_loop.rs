fn main() {
    let banned = ["darn", "heck"];
    let mut comment = String::from("darn it, darn this");
    let mut changes = 0;
    for word in banned {
        if comment.contains(word) {
            let stars = "*".repeat(word.len());
            comment = comment.replace(word, &stars);
            changes += 1;
        }
    }
    let shown: &str = &comment;
    println!("{shown} ({changes})");
    comment.truncate(4);
    println!("{comment}");
}
