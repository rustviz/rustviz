struct Book {
    title: String,
    author: String,
}
struct Page {
    number: i32,
    chapter: i32,
}
struct Ticket(String);
fn make() -> String { String::new() }

fn move_a_pair(ready: bool) {
    let pair = (String::new(), String::new());
    while ready {
    }
    let other = pair;
}

fn pair_in_the_body(ready: bool) {
    while ready {
        let pair = (make(), make());
        let other = pair;
    }
}

fn copy_a_pair(ready: bool) {
    while ready {
        let pair = (2, 3);
        let other = pair;
    }
}

fn title_and_author(ready: bool, title: String) {
    let book = Book { title, author: make() };
    while ready {
    }
    let other = book;
}

fn build_a_book(ready: bool) {
    while ready {
        let book = Book { title: make(), author: make() };
    }
}

fn replace_a_book(ready: bool) {
    let mut book = Book { title: make(), author: make() };
    while ready {
        book = Book { title: make(), author: make() };
    }
    let other = book;
}

fn number_a_page(ready: bool) {
    while ready {
        let page = Page { number: 3, chapter: 1 };
        let copy = page;
    }
}

fn keep_a_ticket(ready: bool) {
    let mut ticket = Ticket(make());
    while ready {
        ticket = Ticket(make());
    }
    let other = ticket;
}

fn keep_an_option(ready: bool) {
    let mut option = Some(String::new());
    while ready {
        option = Some(String::new());
    }
    let other = option;
}

fn assemble_after_the_loop(ready: bool) {
    let mut title = String::new();
    while ready {
        title = make();
    }
    let book = Book { title, author: make() };
}

fn two_tickets(ready: bool) {
    while ready {
        let pair = (Ticket(make()), Ticket(make()));
    }
}
