#![allow(unused)]

fn with_both(text: &str, word: &str) -> bool {
    str::contains(text, word)
}

fn with_a_string(text: String, word: String) -> bool {
    str::contains(&text, &word)
}

fn with_a_letter(text: &str) -> bool {
    str::contains(text, 'x')
}

fn address(text: &str, query: &str) -> bool {
    text.contains(&query)
}

fn another_address(text: String, query: &str) -> bool {
    text.contains(&query)
}

fn twice(text: String) -> bool {
    text.contains(&"the")
}

fn looking(text: &mut String, q: &String) -> bool {
    text.contains(q)
}

fn with_a_block(text: String, mut query: String) -> bool {
    text.contains({
        query.clear();
        &query
    })
}

fn temporary(text: String) -> bool {
    text.contains(&String::from("A"))
}

fn in_a_temporary() -> bool {
    String::from("abc").contains("a")
}

fn pattern_by_name(text: String) -> bool {
    let word = String::from("yes");
    let pattern = &word;
    text.contains(pattern)
}

fn borrowed_word(text: String, query: String, early: bool) -> bool {
    text.contains(if early { &text } else { &query })
}

fn starts_with_a_letter(text: String, c: char) -> bool {
    text.starts_with(c) || text.ends_with(c)
}
