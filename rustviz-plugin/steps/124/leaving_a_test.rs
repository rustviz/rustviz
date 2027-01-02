fn find() -> Option<String> { None }
fn read(value: bool) {}

fn leave_a_match(finish: bool) {
    loop {
        match find() {
            None => {}
            _ => {
                if finish {
                    break;
                }
            }
        }
    }
}

fn try_another_match(open: bool, skip: bool) {
    while open {
        match find() {
            None => {
                if skip {
                    continue;
                }
            }
            _ => {}
        }
        read(open);
    }
}

fn leave_the_first_arm(open: bool, finish: bool) {
    while open {
        if let None = find() {
            if finish {
                break;
            }
        }
        read(open);
    }
}

fn skip_the_other_arm(open: bool) {
    while open {
        if let None = find() {
            read(open);
        } else {
            continue;
        }
    }
}

fn leave_the_test(finish: bool) {
    while let None = find() {
        if finish {
            break;
        }
    }
}

fn two_open_results(open: bool, skip: bool) {
    while let None = find() {
        let book = String::new();
        match find() {
            None => {
                let ticket = String::new();
                if skip {
                    continue;
                }
                read(open);
            }
            _ => {}
        }
    }
}
