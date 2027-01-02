#![allow(unused)]

fn show(title: &String, pages: i32) -> bool {
    !title.is_empty() && pages > 0
}

fn last_call(red: String, blue: String) -> bool {
    let books = vec![&red, &blue];
    show(books[0], 3)
}

fn last_call_or_skip(ready: bool, red: String, blue: String) -> bool {
    let books = vec![&red, &blue];
    ready && show(books[0], 3)
}

fn last_copy(red: String, blue: String) {
    let books = vec![&red, &blue];
    let title = books[0];
    println!("{title}");
}

fn assign_then_print(red: String, blue: String) {
    let books = vec![&red, &blue];
    let title;
    title = books[0];
    println!("{title}");
}

fn selected_title(first: bool, red: String, blue: String) {
    let books = vec![&red, &blue];
    let title = if first { books[0] } else { books[1] };
    println!("{title}");
}

fn clear_then_show(red: String, blue: String) -> bool {
    let mut books = vec![&red, &blue];
    show(books[0], {
        books.clear();
        3
    })
}

fn show_a_choice(first: bool, red: String, blue: String) -> bool {
    let books = vec![&red, &blue];
    show(if first { books[0] } else { books[1] }, 3)
}

fn unpack_a_title(red: String, blue: String) {
    let books = vec![&red, &blue];
    let box_of_books = vec![books[0]];
    println!("{box_of_books:?}");
}
