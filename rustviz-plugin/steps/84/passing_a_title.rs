#![allow(unused)]

fn first<'a>(title: &'a String, other: &String) -> &'a String {
    title
}

fn choose_from_two_lists(early: bool, red: String, blue: String) {
    let morning = vec![&red];
    let evening = vec![&blue];
    let title = if early { morning[0] } else { evening[0] };
    let old = (morning, evening);
    println!("{title}");
}

fn choose_in_statements(early: bool, red: String, blue: String) {
    let books = vec![&red, &blue];
    let title;
    if early {
        title = books[0];
    } else {
        title = books[1];
    }
    let old = books;
    println!("{title}");
}

fn another_title(late: bool, red: String, blue: String) {
    let books = vec![&red, &blue];
    let mut title = books[0];
    if late {
        title = books[1];
    }
    let old = books;
    println!("{title}");
}

fn first_title(red: String, blue: String, green: String) {
    let books = vec![&red, &blue];
    let title = first(books[0], &green);
    let old = books;
    let free = green;
    println!("{title}");
}

fn selected_shelf(early: bool, red: String, blue: String) {
    let books = vec![&red, &blue];
    let selected = vec![if early { books[0] } else { books[1] }];
    let old = books;
    println!("{selected:?}");
}

fn short_list(books: Vec<&String>, early: bool) -> &String {
    if early { books[0] } else { books[1] }
}

fn empty_title(ready: bool, red: String, blue: String) -> bool {
    let books = vec![&red, &blue];
    ready || books[0].is_empty()
}

fn printed_title(early: bool) {
    let titles = vec!["Heidi", "Emma"];
    let current = match early {
        true => titles[0],
        false => titles[1],
    };
    println!("{current}");
}
