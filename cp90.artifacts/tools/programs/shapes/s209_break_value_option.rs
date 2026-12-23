fn pick(mut names: Vec<String>) -> Option<String> {
    let chosen = loop {
        let next = names.pop();
        if next.is_none() {
            break None;
        }
        if names.len() < 3 {
            break next;
        }
    };
    println!("{chosen:?}");
    chosen
}
