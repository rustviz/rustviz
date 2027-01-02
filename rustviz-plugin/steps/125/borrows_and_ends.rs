fn find() -> Option<String> { None }
fn read(book: &String) {}
fn change(book: &mut String) {}

fn while_open(mut book: String, open: bool) {
    let page = &mut book;
    while open {
        change(page);
    }
}

fn while_nothing_is_found(mut book: String) {
    let page = &mut book;
    while let None = find() {
        change(page);
    }
    read(&book);
}

fn read_in_each_iteration(book: String) {
    let page = &book;
    while let None = find() {
        read(page);
    }
}

fn leave_early(mut book: String, finish: bool) {
    let page = &mut book;
    while let None = find() {
        if finish {
            break;
        }
        page.push_str(".");
    }
}

fn else_on_its_own_row(mut book: String, open: bool) {
    let page = &mut book;
    if open {
        change(page);
    } else
    {
        read(&book);
    }
}

fn arm_below_its_pattern(mut book: String, open: bool) {
    let page = &mut book;
    match open {
        true => change(page),
        false =>
        {
            read(&book);
        }
    }
}
