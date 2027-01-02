#![allow(unused)]

fn pick<'a>(x: &'a String, y: &'a String) -> &'a String {
    x
}

fn first<'a>(x: &'a String, y: &String) -> &'a String {
    x
}

fn third(ready: bool) {
    let names = vec!["hi", "lo", if ready { "a" } else { "b" }];
    println!("{names:?}");
}

fn second(ready: bool) {
    let names = vec!["hi", if ready { "a" } else { "b" }];
    println!("{names:?}");
}

fn fourth(ready: bool, name: String) {
    let names = vec!["Tom", "Sue", "Tim", if ready { &name } else { "Joe" }];
    println!("{names:?}");
}

fn two_choices(ready: bool, second: bool, name: String) {
    let names = vec![if ready { "Joe" } else { "Tim" }, if second { &name } else { "Tom" }];
    println!("{names:?}");
}

fn one_title(ready: bool, red: String, blue: String) {
    let names = vec![pick(if ready { &red } else { &blue }, &blue)];
    println!("{names:?}");
}

fn three_titles(ready: bool, red: String, blue: String) {
    let names = vec![
        &blue,
        &blue,
        pick(if ready { &red } else { &blue }, &blue),
    ];
    println!("{names:?}");
}

fn first_only(ready: bool, red: String, blue: String) {
    let names = vec![first(if ready { &red } else { &blue }, &blue)];
    println!("{names:?}");
}

fn from_a_parameter(ready: bool, name: &str) {
    let names = vec!["Joe", name, if ready { "Bob" } else { "Tom" }];
    println!("{names:?}");
}

fn two_titles(ready: bool, red: String, blue: String) {
    let names = vec![pick(if ready { &red } else { &blue }, &blue); 2];
    println!("{names:?}");
}

fn titles_on_an_arm(ready: bool, empty: bool, red: String, blue: String) {
    if !empty {
        let names = vec![pick(if ready { &red } else { &blue }, &blue)];
        println!("{names:?}");
    }
}
