fn read(numbers: &Vec<i32>) {}
fn touch(book: &mut String) {}
fn check(ticket: String) -> bool { false }

fn read_after_a_push(ready: bool) {
    let mut numbers = Vec::new();
    while ready {
        let r = &numbers;
        read(r);
        numbers.push(1);
        read(r);
    }
}

fn use_both_addresses(ready: bool, mut first: String, mut second: String) {
    let mut r = &mut first;
    while ready {
        let prior = r;
        r = &mut second;
        touch(prior);
    }
    touch(r);
}

fn use_the_ticket_again(mut ticket: String) {
    while check(ticket) {
        ticket = String::new();
    }
    let unused = ticket;
}
