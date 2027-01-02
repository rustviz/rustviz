#![allow(unused)]

fn title() -> String {
    String::from(" Red ")
}

fn copy_title(s: &String) -> &String {
    s
}

fn same(s: &mut String) -> &mut String {
    s
}

fn view(s: &String) -> &str {
    s
}

fn trimmed_title(s: &mut String) -> &str {
    s.trim()
}

fn either<'a>(a: &'a str, b: &'a str) -> &'a str {
    a
}

fn hold<'a>(a: &'a String, b: &'a String) -> &'a String {
    a
}

fn right<'a>(a: &String, b: &'a String) -> &'a String {
    b
}

fn left<'a>(a: &'a String, b: &String) -> &'a String {
    a
}

fn keep<'a>(a: &'a mut String, b: &'a String) -> &'a mut String {
    a
}

fn display(x: &str) {
    println!("{x}");
}

fn label(x: &String) {
    println!("{x}");
}

fn compare(x: &str, n: i32) -> bool {
    x.len() > 0 && n > 0
}

fn page_number(x: &i32) -> &i32 {
    x
}

fn longer(ready: bool) {
    let long = ready && String::from(" red ")
        .trim()
        .len()
        > 2;
}

fn long_enough(ready: bool) -> bool {
    ready || !title().trim().is_empty()
}

fn length() -> usize {
    title().trim().len()
}

fn trimmed() -> bool {
    title().trim_start().is_empty()
}

fn plain() -> usize {
    title().as_str().len()
}

fn copy() -> usize {
    copy_title(&title()).len()
}

fn read() -> bool {
    !view(&title()).is_empty()
}

fn pass() {
    display(title().trim());
}

fn same_call() {
    label(copy_title(&title()));
}

fn pass_twice() {
    label(copy_title(copy_title(&title())));
}

fn slice() {
    display(copy_title(&title()));
}

fn several_calls() {
    display(title().as_str().trim().trim_end());
}

fn in_a_print() {
    println!("{}", title().trim());
}

fn a_second_print() {
    println!("{}", copy_title(&title()));
}

fn call_in_a_print() {
    println!("{}", title().trim().len());
}

fn both() {
    println!("{} {}", title().trim(), title().as_str());
}

fn same_text(x: &str) -> bool {
    title().trim() == x
}

fn same_ending(x: &str) -> bool {
    x == title().trim()
}

fn different() -> bool {
    title().trim() != title().trim()
}

fn check(x: &str) {
    assert_eq!(title().trim(), x);
}

fn check_two() {
    assert_ne!(title().trim(), title().trim());
}

fn on_the_right(flag: bool) -> bool {
    flag && title().trim() == "Red"
}

fn short(ready: bool, name: String) {
    if ready && title().trim().len() > 2 {
        println!("{name}");
    }
}

fn assigned(ready: bool, mut empty: bool) {
    empty = ready && title().trim().is_empty();
}

fn not_needed() {
    title().trim();
}

fn mutable() {
    same(&mut title()).push('!');
}

fn from_mutable() {
    display(trimmed_title(&mut title()));
}

fn passed() -> usize {
    same(&mut title()).len()
}

fn page(x: i32) -> bool {
    page_number(&(x + 1)) > &x
}

fn on_both_sides(x: i32, y: i32) -> bool {
    page_number(&(x + 1)) > page_number(&(y + 1))
}

fn take_second(x: String) {
    label(right(&title(), &x));
}

fn take_first(x: String) {
    label(left(&title(), &x));
}

fn pair(x: String) {
    label(hold(&x, &title()));
}

fn both_fresh() {
    label(hold(&title(), &title()));
}

fn mut_and_shared(mut x: String) {
    keep(&mut x, &title()).push('!');
    x.clear();
}

fn using_a_temporary(x: String) {
    keep(&mut title(), &x).push('!');
}

fn earlier(mut x: String) {
    compare(x.clone().trim(), {
        x.clear();
        3
    });
}

fn later(mut x: String) {
    compare(either(x.trim(), title().trim()), {
        let n = x.len();
        3
    });
    x.clear();
}

fn two_results() {
    display(either(title().trim(), title().trim_end()));
}

fn three_results() {
    display(either(
        either(title().trim(), title().trim()),
        title().trim(),
    ));
}

fn list() -> usize {
    vec![1, 2].as_slice().len()
}

fn in_a_list() {
    let sizes = vec![title().trim().len(), 2];
}

fn other(flag: bool) {
    compare(title().trim(), if flag { 1 } else { 2 });
}

fn main() {}
