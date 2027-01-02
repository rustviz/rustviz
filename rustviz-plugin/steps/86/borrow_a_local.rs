fn read(book: &String) {}
fn read_page(page: &i32) {}
fn touch(book: &mut String) {}

fn print_a_local(ready: bool) {
    while ready {
        let book = String::from("a story");
        println!("{book}");
    }
}

fn read_a_local(ready: bool) {
    while ready {
        let book = String::new();
        read(&book);
    }
}

fn give_the_address_a_name(ready: bool) {
    while ready {
        let book = String::new();
        let r = &book;
        read(r);
    }
}

fn borrow_a_number(ready: bool) {
    while ready {
        let page = 12;
        let r = &page;
        read_page(r);
    }
}

fn change_a_local(ready: bool) {
    while ready {
        let mut book = String::new();
        let r = &mut book;
        touch(r);
    }
}

fn read_in_one_arm(ready: bool, lending: bool) {
    while ready {
        if lending {
            let book = String::new();
            let r = &book;
            read(r);
        }
    }
}

fn choose_a_copy(ready: bool, lending: bool) {
    while ready {
        let book = String::new();
        if lending {
            let r = &book;
            read(r);
        } else {
            read(&book);
        }
    }
}

fn use_the_outer_address(ready: bool, first: String) {
    let r = &first;
    while ready {
        let book = String::new();
        let r = &book;
        read(r);
    }
    read(r);
}

fn read_at_the_test(ready: bool) {
    while {
        let book = String::new();
        read(&book);
        ready
    } {
    }
}

fn borrow_twice(ready: bool) {
    while ready {
        let mut book = String::new();
        let r = &book;
        read(r);
        book = String::new();
        read(&book);
    }
}

fn replace_a_local_pointer(ready: bool, other: String) {
    while ready {
        let book = String::new();
        let mut r = &book;
        read(r);
        r = &other;
        read(r);
    }
}
