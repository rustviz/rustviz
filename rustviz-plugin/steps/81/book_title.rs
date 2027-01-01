#![allow(unused)]
fn title() -> String { String::new() }
fn check(name: &String, borrowed: bool) -> bool { borrowed && !name.is_empty() }
fn choose(name: &String, old: bool) -> String { name.clone() }
fn read(name: &String) {}

fn check_title(c: bool, d: bool) -> bool {
    check(&title(), c && (
        d || title().len() > 2
    ))
}

fn check_twice(c: bool) -> bool {
    c || title().clone().is_empty()
}

fn check_a_copy(c: bool, name: String) -> bool {
    c && name.clone().len() > 1
}

fn changed_title(c: bool, mut name: String) {
    name = choose(&title(), c || title().is_empty());
}

fn the_last_line(c: bool) {
    let result = {
        read(&choose(&title(), c && title().is_empty()))

    };
}

fn longer_than_two(c: bool) -> bool {
    c && (
        (title())
            .len()
        > 2
    )
}

fn chosen(d: bool, c: bool) -> bool {
    match d {
        true => c && title().len() > 2,
        false => title().is_empty(),
    }
}
