#![allow(unused)]

fn title() -> String {
    String::from(" book ")
}

fn borrow(title: &String) -> &String {
    title
}

fn change(title: &mut String) -> &mut String {
    title
}

fn shorten(title: &mut String) -> &str {
    title.trim()
}

fn pass<'a>(title: &'a str, other: &'a str) -> &'a str {
    title
}

fn display(title: &str) {
    println!("{title}");
}

fn show(title: &str, number: i32) {
    println!("{title} {number}");
}

fn page(v: &i32) -> &i32 {
    v
}

fn count(v: &i32) -> i32 {
    *v
}

fn names() -> Vec<String> {
    vec![String::new()]
}

fn run(v: Vec<i32>) {}

fn at_the_end() -> usize {
    String::from("Hello").trim().len()
}

fn description() -> usize {
    " word ".to_string().trim().len()
}

fn building_a_title() -> String {
    title().trim().to_string()
}

fn change_a_title() {
    change(&mut title()).clear();
}

fn borrowing_a_list() {
    run(vec![1, 2, 3].as_slice().to_vec());
}

fn title_lengths() -> usize {
    names().as_slice().len()
}

fn lengths() -> usize {
    vec![title(), title()].as_slice().len()
}

fn choices(flag: bool) {
    if flag {
        display(title().trim())
    } else {
        display(title().trim())
    }
    display(title().trim_end());
}

fn more_choices(flag: bool, mut s: String) {
    if flag {
        s.clear();
    }
    show(title().trim(), if flag { 1 } else { 2 });
}

fn a_borrow_across_a_test(flag: bool, s: String) {
    show(pass(title().trim(), s.trim()), if flag { 1 } else { 2 });
}

fn several_calls(flag: bool, s: String) {
    let n = if flag { title().trim().len() } else { s.len() };
    display(pass(title().trim(), title().trim()));
}

fn the_other_way(flag: bool, s: String) {
    if flag && title().trim().is_empty() || s.trim().is_empty() {
        show(title().trim(), 3);
    }
    display(pass(title().trim(), s.trim()));
}

fn words(mut s: String) {
    s.push_str(&s.clone());
    display(s.clone().trim());
    s.push_str(borrow(&title()));
}

fn picking_a_title(flag: bool, mut s: String) {
    s = if flag {
        title().trim().to_string()
    } else {
        title()
    };
    display(title().trim());
}

fn taking_turns(flag: bool, mut s: String) {
    let number = if flag {
        display(title().trim());
        1
    } else {
        2
    };
    show(pass(title().trim(), s.trim()), number);
}

fn pushed(mut s: String) {
    s.push_str(title().trim());
    s.push_str(change(&mut title()).as_str());
}

fn a_discarded_title() {
    borrow(&title());
}

fn a_discarded_view() {
    pass(title().trim(), title().trim());
}

fn using_the_title() {
    println!("{}", title().as_str());
}

fn two_views() {
    println!("{} {}", title().trim(), title().trim().trim());
}

fn a_page(x: i32) -> i32 {
    count(page(&(x + 1)))
}

fn page_constant() -> i32 {
    count(page(&5))
}

fn a_number(x: i32) -> i32 {
    count(page(page(&(x + 1))))
}

fn number_in_a_print(x: i32) {
    println!("{}", page(&(x + 1)));
}

fn read_the_first(x: i32, s: String) {
    show(borrow(&title()), count(page(&(x + 1))));
}

fn cloned(mut s: String) {
    let ok = s.trim() == s.clone().trim();
    s.clear();
}

fn two_appends(mut text: String) {
    text.push_str(title().trim());
    text.push_str(&text.clone());
}

fn another_copy(ready: bool, mut text: String) {
    if ready && title().trim().is_empty() {
        text.push_str(&text.clone());
    }
    text.push_str(&text.clone());
}

fn the_next_title(ready: bool, mut text: String) {
    display(pass(&text.clone(), title().trim()));
    if ready {
        display(text.clone().trim_end());
    } else {
        text.push_str(&text.clone());
    }
    display(title().trim());
}

fn main() {}
