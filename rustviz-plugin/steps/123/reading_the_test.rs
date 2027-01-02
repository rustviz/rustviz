fn read(value: bool) {}
fn is_open(value: &bool) -> bool { true }
fn below_limit(count: i32) -> bool { true }
fn finish(ticket: String) -> bool { false }

fn read_a_flag(mut open: bool, mut spare: bool) {
    let mut page = &mut open;
    while open {
        page = &mut spare;
        *page = false;
    }
    read(open);
}

fn read_the_flag_again(mut open: bool, skip: bool) {
    let mut page = &mut open;
    while open {
        page = &mut open;
        if skip {
            continue;
        }
        *page = false;
        break;
    }
    read(open);
}

fn change_before_a_break(mut open: bool, mut spare: bool) {
    let mut page = &mut open;
    while open {
        page = &mut spare;
        break;
    }
    read(open);
}

fn choose_a_flag(mut open: bool, mut spare: bool, choose: bool) {
    let mut page = if choose { &mut open } else { &mut spare };
    while open {
        page = &mut spare;
    }
    read(open);
}

fn leave_the_other_flag_alone(mut open: bool, mut spare: bool) {
    let mut page = &mut spare;
    while open {
        *page = true;
        page = &mut spare;
    }
    *page = false;
}

fn compare_the_count(mut count: i32, mut spare: i32) {
    let mut page = &mut count;
    while count > 2 {
        page = &mut spare;
        *page = 1;
    }
}

fn pass_the_count(mut count: i32, mut spare: i32) {
    let mut page = &mut count;
    while below_limit(count) {
        page = &mut spare;
        *page = 1;
    }
}

fn borrow_the_flag(mut open: bool, mut spare: bool) {
    let mut page = &mut open;
    while is_open(&open) {
        page = &mut spare;
        *page = false;
    }
}

fn read_through_an_address(flag: &mut bool) {
    let mut page = &mut *flag;
    while *flag {
        page = &mut *flag;
        *page = false;
    }
}

fn test_a_pattern(mut open: bool, mut spare: bool) {
    let mut page = &mut open;
    while let true =
        open
    {
        page = &mut spare;
        *page = false;
    }
}

fn test_an_option(mut book: Option<String>, mut spare: Option<String>) {
    let mut page = &mut book;
    *page = None;
    while let None = book {
        page = &mut spare;
        *page = None;
    }
}

fn read_twice(mut open: bool, mut spare: bool) {
    let mut page = &mut open;
    while {
        let copy = open;
        read(copy);
        open
    } {
        page = &mut spare;
        *page = false;
    }
}

fn move_the_ticket(mut ticket: String, mut spare: String) {
    let mut page = &mut ticket;
    while finish(ticket) {
        ticket = String::new();
        page = &mut spare;
        *page = String::new();
    }
}

fn keep_a_shared_address(open: bool) {
    let page = &open;
    while open {
        read(*page);
    }
    read(*page);
}
