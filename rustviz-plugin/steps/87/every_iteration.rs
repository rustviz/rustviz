fn read(book: &String) {}
fn touch(book: &mut String) {}
fn take(book: String) {}
fn make() -> String { String::new() }
fn see(numbers: &Vec<i32>) {}
struct Book(String);

fn borrow_newly_made() {
    loop {
        let book = make();
        let r = &book;
        read(r);
    }
}

fn collect_numbers() {
    let mut numbers = Vec::new();
    loop {
        let r = &numbers;
        see(r);
        numbers.push(1);
    }
}

fn move_and_replace(mut first: String, mut second: String) {
    let mut r = &mut first;
    loop {
        let m = r;
        touch(m);
        r = &mut second;
    }
}

fn replace_in_one_arm(mut book: String, send: bool) {
    loop {
        if send {
            take(book);
        }
        book = make();
    }
}

fn carry_two_readers(first: String, second: String) {
    let mut r = &first;
    let mut p = &second;
    loop {
        read(p);
        p = r;
        r = &second;
    }
}

fn take_before_the_loop(book: String) {
    take(book);
    loop {
    }
}

fn build_a_pair() {
    loop {
        let pair = (make(), make());
        let other = pair;
    }
}

fn replace_a_book() {
    let mut book = Book(make());
    loop {
        book = Book(make());
    }
}

fn assign_from_a_choice(ready: bool, mut book: String) {
    loop {
        take(book);
        book = if ready { make() } else { String::new() };
    }
}

fn replace_from_a_match(ready: bool, mut book: String) {
    loop {
        take(book);
        book = match ready {
            true => make(),
            false => String::new(),
        };
    }
}

fn borrow_then_choose(first: String, second: String, ready: bool) {
    let mut p = &first;
    loop {
        read(p);
        p = if ready { &first } else { &second };
    }
}

fn two_moves(first: String, second: String, ready: bool) {
    if ready {
        take(first);
    } else {
        take(second);
    }
    loop {
    }
}
