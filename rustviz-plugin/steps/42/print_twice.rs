fn borrow(a: bool, b: bool, mut text: String) {
    let r = &text;
    let copy = r;
    if a {
        print!("{}", r);
    }
    if b {
        println!("{copy} {copy:?}");
    }
    text.push_str("!");
}

fn someday(mut msg: String) {
    let first = &msg;
    if false {
        println!(
            "{name}",
            name = first,
        );
    }
    msg.push_str("!");
}

fn badges(n: u8, label: String, width: usize) {
    match n {
        0 => eprint!("{label:width$}"),
        1 => eprintln!("{0} {0:?}", label),
        _ => println!(),
    }
}
