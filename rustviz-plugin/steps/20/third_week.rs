#![allow(unused)]

fn first_number() {
    let v = vec![1, 2, 3];
    let first = &v[0];
    println!("{first}");
}

fn total_score() {
    let points = vec![8, 10, 7];
    let total = points[0] + points[1] + points[2];
    println!("{total}");
}

fn borrow_a_title() {
    let titles = vec![String::from("Summer"), String::from("Autumn")];
    let i = 1;
    let book = &titles[i];
    println!("{book}");
}

fn last_seat() {
    let mut seats = vec![10, 11, 12];
    let last = seats.len() - 1;
    let next = seats[last] + 1;
    seats.push(next);
}

fn same_title() {
    let old = String::from("The Sea");
    let new = String::from("The Sea");
    let same = old == new;
    println!("{old} {same}");
}

fn different_names() {
    let name = String::from("June");
    let other = name.clone();
    let different = name != other;
    let students = vec![name, other];
    println!("{different} {students:?}");
}

fn alphabetical_order() {
    let first = String::from("Rose");
    let second = String::from("Fern");
    let ordered = first < second;
    println!("{ordered}");
}

fn add_surname() {
    let mut name = String::from("Ana ");
    let surname = String::from("Silva");
    name.push_str(&surname);
    println!("{name} {surname}");
}

fn join_names() {
    let first = String::from("Raj ");
    let last = String::from("Shah");
    let name = first + &last;
    println!("{name}");
}

fn price_label() {
    let label = String::from("$12");
    let price = &label[1..];
    println!("{price}");
}

fn next_page() {
    let page = 9;
    println!("Next page {}", page + 1);
}

fn count_tickets() {
    let tickets = vec![1, 2, 3];
    println!("Tickets left {}", tickets.len() - 1);
}

fn copy_a_message() {
    let message = String::from("Welcome");
    println!("{}", message.clone());
    println!("{message}");
}

fn reverse_pages() {
    let mut pages = vec![1, 2, 3];
    pages.reverse();
    println!("{pages:?}");
}

fn sort_numbers() {
    let mut numbers = vec![7, 2, 6];
    numbers.sort();
    println!("{numbers:?}");
}

fn count_colors() {
    let count = vec!["red", "green", "blue"].len();
    println!("{count}");
}

fn copy_length() {
    let name = String::from("Oak");
    let size = name.clone().len();
    println!("{name} {size}");
}

fn last_ticket() {
    let mut tickets = vec![String::from("A"), String::from("B")];
    let last = tickets.pop();
    println!("{tickets:?} {last:?}");
}

fn count_books() {
    let a = String::from("Trees");
    let b = String::from("Birds");
    let books = vec![&a, &b];
    let count = books.len();
    let shelf = vec![a, b];
    println!("{count} {shelf:?}");
}

fn give_a_point() {
    let mut scores = vec![0; 3];
    scores.push(scores.len());
    let results = scores;
    println!("{results:?}");
}
