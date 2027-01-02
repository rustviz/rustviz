#![allow(unused)]

fn find_a(name: String) -> bool { name.contains("a") }

fn vowel(name: &str) -> bool { name.contains('a') || name.contains('e') }

fn letter(name: String, c: char) -> bool { name.contains(c) }

fn part(whole: &str, part: &str) -> bool { whole.contains(part) }

fn word(text: String, query: String) -> bool { text.contains(&query) }

fn two_strings(text: &String, query: &String) -> bool { text.contains(query) }

fn ask(question: String, key: &str) -> bool { question.contains(key) }

fn typed(text: &str, query: String) -> bool { text.contains(&query) }

fn trimmed(name: String, query: String) -> bool {
    name.trim().contains(query.trim())
}

fn always(name: String) -> bool {
    name.contains(&name)
}

fn part_of_a_word(name: String) -> bool {
    name.contains(&name[0..1])
}

fn choose(name: String, ready: bool) -> bool {
    name.contains(if ready { "AA" } else { "BB" })
}

fn choose_a_letter(name: String, ready: bool) -> bool {
    name.contains(if ready { 'A' } else { 'B' })
}

fn beginning(name: String) -> bool { name.starts_with("Dr") || name.starts_with("Mrs") }

fn ending(name: &str) -> bool { name.ends_with('?') }

fn find_both(name: String) -> bool {
    !name.is_empty() && (name.contains("a") || name.contains("b"))
}

fn print_then_change(mut name: String, mut query: String) {
    println!("{}", name.contains(&query));
    name.clear();
    query.clear();
}

fn clear(mut q: String, mut s: String) {
    if q.contains(&s) && !s.is_empty() {
        q.clear();
        s.clear();
    } else {
        s.clear();
        q.clear();
    }
}

fn search(books: Vec<String>, query: &str) -> bool {
    books[0].contains(query)
}

fn from_a_list(books: Vec<&str>, query: &str) -> bool {
    books[0].contains(query)
}
