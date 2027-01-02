#![allow(unused)]
fn measure(s: &str) -> usize { s.len() }
fn say(s: &String) { println!("{s}"); }
fn two(s: &String, n: usize) { println!("{s} {n}"); }
fn number(n: &i32) { println!("{n}"); }
fn one<'a>(s: &'a str, t: &str) -> &'a str { s }

fn print_measure(flag: bool, a: String, b: String, c: String) {
    let books = vec![&a, &b];
    println!("{}", measure(if flag { books[0] } else { &c }));
}
fn other_first(flag: bool, a: String, b: String, c: String) {
    let books = vec![&a, &b];
    say(if flag { &c } else { books[0] });
}
fn borrowing_again(flag: bool, a: String, b: String) {
    let books = vec![&a, &b];
    say(if flag { books[0] } else { &b });
}
fn three_choices(n: i32, a: String, b: String, c: String) {
    let books = vec![&a, &b];
    say(match n {
        0 => books[0],
        1 => books[1],
        _ => &c,
    });
}
fn trim(flag: bool, a: String, b: String, c: String) -> usize {
    let books = vec![&a, &b];
    measure(if flag { books[0] } else { c.trim() })
}
fn untitled(flag: bool, a: String, b: String) -> usize {
    let books = vec![&a, &b];
    measure(if flag { books[0] } else { "untitled" })
}
fn using_a_name(flag: bool, a: String, b: String, c: String) -> usize {
    let books = vec![&a, &b];
    let title = &c;
    measure(if flag { books[0] } else { title })
}
fn trim_both(flag: bool, a: String, b: String, c: String) -> usize {
    let books = vec![&a, &b];
    measure(if flag { books[0].trim() } else { c.trim() })
}
fn slice(flag: bool, a: String, b: String, c: String) -> usize {
    let books = vec![&a, &b];
    measure(if flag { books[0].as_str() } else { &c })
}
fn words(flag: bool, a: &str, b: &str, c: String) -> usize {
    let books = vec![a, b];
    measure(if flag { books[0] } else { c.trim() })
}
fn which_number(flag: bool, a: i32, b: i32, c: i32) {
    let numbers = vec![&a, &b];
    number(if flag { numbers[0] } else { &c });
}
fn next_use(flag: bool, a: String, b: String, c: String) {
    let mut books = vec![&a, &b];
    two(if flag { books[0] } else { &c }, {
        books.clear();
        books.len()
    });
}
fn another_book(flag: bool, mut a: String, mut b: String, c: String) {
    let books = vec![&a, &b];
    say(if flag {
        books[0]
    } else {
        a.push('!');
        b.push('!');
        &c
    });
}
fn keep_one(flag: bool, a: String, b: String, c: String, d: String) {
    let books = vec![&a, &b];
    let title = one(if flag { books[0] } else { &c }, &d);
    println!("{title}");
}
fn keep_word(flag: bool, a: String, b: String, d: String) {
    let books = vec![&a, &b];
    let title = one(if flag { books[0] } else { "untitled" }, &d);
    println!("{title}");
}
fn another(a: &str, b: &str) { println!("{a} {b}"); }

fn second(flag: bool, a: String, b: String, c: String) {
    let books = vec![&a, &b];
    another(&a, if flag { books[0] } else { &c });
}
fn add(flag: bool, a: String, b: String, c: String, title: String) -> String {
    let books = vec![&a, &b];
    title + if flag { books[0] } else { &c }
}
fn extend(flag: bool, a: String, b: String, c: String, mut title: String) {
    let books = vec![&a, &b];
    title += if flag { books[0] } else { &c };
    println!("{title}");
}
fn push(flag: bool, a: String, b: String, c: String, mut title: String) {
    let books = vec![&a, &b];
    title.push_str(if flag { &c } else { books[0] });
    println!("{title}");
}
fn print_after(flag: bool, a: String, b: String, c: String) {
    let books = vec![&a, &b];
    another(if flag { books[0] } else { "untitled" }, {
        println!("{books:?}");
        &c
    });
}
fn read_again(flag: bool, a: String, b: String, c: String) {
    let books = vec![&a, &b];
    two(if flag { books[0] } else { &c }, {
        println!("{books:?}");
        books.len()
    });
}
