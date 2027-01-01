fn announce(send: bool, mut title: String) {
    let name = &title;
    if send {
        println!("{name}");
    } else {
        title.push_str("?");
    }
    println!("{title}");
}
