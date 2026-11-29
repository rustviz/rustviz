fn consume(_: String) {}

fn owner_window() {
    let text = String::new();
    consume(text);
}

fn reference_window() {
    let mut value = 7;
    let r = &value;
    let read = *r;
    value += read;
    let _ = value;
}

fn successive_owner_windows() {
    let mut text = String::new();
    consume(text); text = String::new();
    consume(text);
}

fn successive_reference_windows() {
    let mut first = 1;
    let mut second = 2;
    let mut r = &first;
    let read = *r;
    first += read;
    r = &second;
    let read = *r;
    second += read;
    let _ = (first, second);
}

fn lender_windows() {
    let mut value = 7;
    let shared = &value;
    let read = *shared;
    value += read;
    let unique = &mut value;
    *unique += 1;
    let _ = value;
}

fn see(_: &String) {}

fn temporary_window() {
    let r = &String::new();
    see(r);
}
