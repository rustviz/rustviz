#![allow(unused)]
fn first_word(s: &str) -> &str {
    s.trim_start()
}

fn last_word(s: &str) -> &str {
    s.trim_end()
}

fn side(name: String) {
    let text = name.trim_end_matches(' ');
    println!("{text}");
    let copy = name;
}

fn label(owner: String) {
    let text: &str = &owner;
    let label = String::from(text);
    let next = owner;
    println!("{label}");
}

fn note(text: &str) -> String {
    text.replace(" ", "-")
}

fn tea(text: String, old: String, new: String) {
    let changed = text.replace(&old, &new);
    let names = vec![text, old, new];
    println!("{changed}");
}

fn full_title(first: String, second: String) {
    let name = first.replacen(&second, "", 1);
    let letters = vec![first, second];
}

fn remove_spaces(mut title: String) {
    let size = title.trim_start().len();
    title.clear();
}

fn save_as_name(mut title: String) {
    let short = str::trim_end(&title);
    println!("{short}");
    title.clear();
}

fn names_on_one_line(mut a: String, mut b: String, ready: bool) {
    let name = if ready { a.trim_start() } else { b.trim_end() };
    println!("{name}");
    a.clear();
    b.clear();
}

fn take_a_copy(s: &str) -> String {
    String::from(s)
}

fn fourth(s: &str) -> String {
    s.repeat(4)
}

fn winner(a: i32, b: i32) -> i32 {
    std::cmp::max(a, b)
}

fn switch(mut red: String, mut blue: String) {
    std::mem::swap(&mut red, &mut blue);
    println!("{red} {blue}");
}

fn exchange(mut name: String) -> String {
    std::mem::take(&mut name)
}

fn saved(name: String) -> String {
    std::convert::identity(name)
}

fn first_letters(words: &[u8]) -> &[u8] {
    words.trim_ascii()
}

fn repeat_a_row(row: Vec<i32>) {
    let s = row.as_slice();
    println!("{s:?}");
}

fn before(row: &[u8]) -> &[u8] {
    row.trim_ascii_start()
}

fn large(value: &i32) -> i32 {
    value + 10
}

fn both(left: &i32, right: &i32) -> i32 {
    left + right
}

fn equal(x: &i32, y: &i32) -> bool {
    x == y
}

fn as_text(n: i32) -> String {
    n.to_string()
}

fn from_a_letter(a: char) -> String {
    String::from(a)
}

fn choose(x: String, y: String) -> String {
    std::cmp::min(x, y)
}

fn square(u: &i32) -> i32 {
    i32::pow(*u, 2)
}
