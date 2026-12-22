fn main() {
    let mut page = String::from("my day\nI slept.");
    let title = match page.find('\n') {
        Some(end) => &page[..end],
        None => page.as_str(),
    };
    let heading = title.to_uppercase();
    if title.len() > 40 {
        println!("{title} is too long");
        return;
    }
    page.insert_str(0, "\n\n");
    page.insert_str(0, &heading);
    println!("{page}");
}
