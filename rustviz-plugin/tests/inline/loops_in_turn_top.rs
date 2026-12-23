fn two(words: Vec<String>, sizes: &[usize]) -> usize {
    let mut total = 0;
    for word in &words {
        total += word.len();
    }
    for size in sizes {
        println!("{size}");
        total += *size;
    }
    let after = words;
    println!("{}", after.len());
    total
}

fn in_closure() {
    let show = |more: &[String]| {
        for a in more {
            println!("{a}");
        }
        for b in more {
            println!("{b}");
        }
    };
    show(&[]);
}
