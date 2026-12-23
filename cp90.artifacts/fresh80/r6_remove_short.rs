fn main() {
    let mut words = vec![
        String::from("an"),
        String::from("orange"),
        String::from("is"),
        String::from("round"),
    ];
    let mut removed = String::new();

    let mut index = 0;
    while index < words.len() {
        if words[index].len() < 3 {
            let word = words.remove(index);
            removed.push_str(&word);
            removed.push(' ');
        } else {
            index += 1;
        }
    }

    println!("Kept: {:?}", words);
    println!("Removed: {}", removed);
}
