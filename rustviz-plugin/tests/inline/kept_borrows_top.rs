fn by_arm(words: &[String]) {
    let mut last = &words[0];
    for word in words {
        match word.len() {
            0 => println!("empty"),
            _ => last = word,
        }
    }
    println!("{last}");
}

fn in_closure() {
    let show = |list: &[String]| {
        let mut previous = &list[0];
        for word in list {
            if word != previous {
                previous = word;
            }
        }
        println!("{previous}");
    };
    show(&[String::new()]);
}

fn by_while(words: Vec<String>) {
    let mut last = &words[0];
    let mut at = 0;
    while let Some(word) = words.get(at) {
        if word > last {
            last = word;
        }
        at += 1;
    }
    println!("{last}");
}
