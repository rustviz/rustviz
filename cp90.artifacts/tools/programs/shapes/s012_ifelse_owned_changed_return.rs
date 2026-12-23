fn shorten(mut title: String, max: usize) -> String {
    if title.is_empty() {
        title.push_str("untitled");
    } else {
        title.push('.');
    }
    if title.len() <= max {
        return title;
    }
    title.truncate(max);
    title
}
