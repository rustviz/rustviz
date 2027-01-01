#![allow(unused)]

fn show(open: bool, title: String, other: String) {
    let longer = title.trim();
    if open && longer == "Rust" || other == "Book" {
        println!("Open");
    }
    println!("{title} {other}");
}

fn longer(first: String, second: String, ready: bool) {
    if ready && first == second {
        println!("{first}");
    } else if first < second || !ready {
        println!("{second}");
    }
}

fn same_title(title: String, more: bool) {
    let same = more && title.clone() == String::from("Trees");
    println!("{title} {same}");
}

fn empty_or_new(title: String, alternate: bool) -> bool {
    alternate || title.trim().is_empty()
}

fn first_choice(page: String, draft: bool, open: bool) {
    let shelf = vec![&page];
    if draft && !shelf.is_empty() || open {
        println!("Draft");
    }
    let printed = page;
}

fn all_titles(ready: bool, page: String, title: String) {
    let shelf = vec![&page, &title];
    if ready && shelf.len() == 2 {
        println!("{shelf:?}");
    }
    let both = vec![page, title];
}

fn saved_title(ready: bool, page: String, title: String) {
    let shelf = vec![&page, &title];
    let check = ready && {
        let n = shelf.len();
        n > 1
    };
    let printed = page;
}

fn book_list(ready: bool, page: String, title: String) {
    let same = ready && vec![page] == vec![title];
    println!("{same}");
}

fn text_from_score(ready: bool, score: usize) {
    let check = ready && format!("Score {score}").len() > 5;
    println!("{check}");
}

fn check_two(ready: bool, score: usize) -> bool {
    ready && format!("{score}") == format!("{score}")
}
