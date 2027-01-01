#![allow(unused)]

fn send(message: String) -> bool {
    !message.is_empty()
}

fn a_flag(open: bool) {
    println!("{}", !open);
}

fn both(open: bool, ready: bool) {
    println!("{}", open && ready);
}

fn either(open: bool, ready: bool) -> String {
    format!("Come in? {}", open || ready)
}

fn two_tests(open: bool, ready: bool) {
    println!("{} {}", open && ready, !open || !ready);
}

fn printed_move(ready: bool, message: String) {
    println!("Sent? {}", ready && send(message));
}

fn printed_check(ready: bool, name: String) {
    println!("{} {}", name, ready && !name.is_empty());
}

fn printed_length(ready: bool, title: String) {
    println!("{}", ready && title.clone().len() > 2);
}

fn printed_score(ready: bool, n: i32, taken: bool) {
    println!("{} {} {}", n + 1, !ready || n > 1, ready && !taken);
}

fn printed_title(ready: bool, title: String) {
    println!("{} {}", title.clone(), ready && title == "Trees");
}

fn printed_negation(ready: bool, n: u32) {
    println!("{}", !(ready || n == 0));
}

fn printed_earlier(ready: bool, mut title: String) {
    println!("{} {}", ready && {
        title.push('!');
        !title.is_empty()
    }, title);
}

fn first_call(open: bool, title: String) {
    println!("{}", send(title) && open);
}

fn nested_print(open: bool, done: bool) {
    if open && !done {
        println!("Ready? {}", open || done);
    }
}
