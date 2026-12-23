fn headline(title: String, extra: Option<String>) -> usize {
    let shown = match &extra {
        Some(text) if text.len() < 10 => text,
        Some(_) => &title,
        None => &title,
    };
    println!("{shown}");
    let size = shown.len();
    drop(extra);
    size + title.len()
}
