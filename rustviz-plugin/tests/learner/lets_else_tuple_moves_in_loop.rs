fn main() {
    let pairs = vec![
        (Some(String::from("sun")), 3),
        (None, 5),
        (Some(String::from("moon")), 0),
    ];
    let mut kept = Vec::new();
    for pair in pairs {
        let (Some(word), size) = pair else {
            println!("no word");
            continue;
        };
        if size == 0 {
            println!("drop {word}");
            break;
        }
        kept.push(word);
    }
    println!("{kept:?}");
}
