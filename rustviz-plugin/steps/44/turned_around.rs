fn keep(title: String) {}

fn announce(ready: bool, title: String) {
    let name = &title;
    if !ready {
        println!("{name}");
    } else {
        keep(title);
    }
}

fn pick(direct: bool, a: String, b: String) -> String {
    if !direct { b } else { a }
}
