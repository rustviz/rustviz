fn find() -> Option<String> { None }
fn read(value: bool) {}

fn check_the_shelf(open: bool) {
    while open {
        if let None = find() {
        } else {
        }
    }
}

fn look_in_a_match(open: bool) {
    while open {
        match find() {
            None => {}
            _ => {}
        }
    }
}

fn first_look(open: bool) {
    if let None = find() {
        read(open);
    }
    while open {
        if let None = find() {
            read(open);
        }
    }
    if let None = find() {
        read(open);
    }
}

fn at_the_test() {
    while let None = find() {
    }
}

fn test_inside_a_tested_arm() {
    while let None = find() {
        if let None = find() {
            match find() {
                None => {}
                _ => {}
            }
        }
    }
}

fn start_with_a_choice(open: bool) {
    if open {
        read(open);
    }
    loop {
        if let None = find() {
            read(open);
        }
    }
}
