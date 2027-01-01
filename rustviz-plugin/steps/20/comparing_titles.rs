#![allow(unused)]

fn same_title(a: &String, b: &String) -> bool {
    a == b
}

fn compare_titles(a: String, b: String) {
    let first = &a;
    let other = &b;
    let same = first == other;
    let shelf = vec![a, b];
}

fn returned(a: String, b: String) -> bool {
    let first = &a;
    let other = &b;
    first < other
}

fn same_pointer_twice(a: String) {
    let r = &a;
    let same = r == r;
    let shelf = vec![a];
}

fn two_copies(a: String) {
    let first = &a;
    let last = first;
    let same = first != last;
    let shelf = vec![a];
}

fn compare_numbers(a: &i32, b: &i32) -> bool {
    a == b
}

fn compare_mut(a: &mut String, b: &mut String) {
    let same = a == b;
    a.push('!');
    b.push('?');
}

fn compare_mut_names(mut a: String, mut b: String) {
    let first = &mut a;
    let last = &mut b;
    let same = first >= last;
    first.push('!');
    last.push('?');
}

fn borrowed_shelves(a: &Vec<String>, b: &Vec<String>) -> bool {
    a <= b
}

fn lists_of_references(a: String, b: String) {
    let left = vec![&a];
    let right = vec![&b];
    let first = &left;
    let last = &right;
    let same = first == last;
    let shelf = vec![a, b];
}

fn yellow_cover(a: String) -> bool {
    a == "Yellow"
}

fn yellow_first(a: String) -> bool {
    "Yellow" == a
}

fn one_letter(a: &String) -> bool {
    a == "A"
}

fn named_title(a: String) {
    let title = "Sea";
    let different = a != title;
    let shelf = vec![a];
}

fn same_text(a: &str, b: &str) -> bool {
    a == b
}

fn book_title(a: &str) -> bool {
    a == "Book"
}

fn print_comparisons(a: String, b: String) {
    println!("{} {}", a == "Tea", "Tree" != b);
    let books = vec![a, b];
}

fn two_words() -> bool {
    "Spring" < "Summer"
}

fn two_lists(a: String, b: String) {
    let same = vec![a] == vec![b];
}

fn two_addresses(a: String, b: String) {
    let same = &a == &b;
    let shelf = vec![a, b];
}

fn one_address(a: String, b: String) {
    let first = &a;
    let same = first == &b;
    let shelf = vec![a, b];
}

fn compared_twice(a: String, b: String) {
    let same = &a == &b;
    let different = &a != &b;
    let both = vec![a, b];
}

fn find_a_reference(books: Vec<&String>, page: &String) -> bool {
    books.contains(&page)
}

fn find_a_page(a: String, b: String) {
    let books = vec![&a];
    let page = &b;
    let found = books.contains(&page);
    let both = vec![a, b];
}

fn find_a_title(a: String, b: String) {
    let words = vec![a];
    let name = &b;
    let found = words.contains(name);
    let title = b;
}
