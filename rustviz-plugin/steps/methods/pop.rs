fn take(mut v: Vec<String>) -> Option<String> {
    let last = v.pop();
    v.clear();
    last
}

fn hand_over(last: Option<String>) {}

fn forward(v: &mut Vec<String>) {
    hand_over(v.pop());
}

fn discard(mut words: Vec<String>, mut numbers: Vec<i32>) {
    words.pop();
    numbers.pop();
}

fn replace(v: &mut Vec<String>, mut last: Option<String>) -> Option<String> {
    last = v.pop();
    last
}

fn letters(s: &mut String) -> Option<char> {
    s.pop()
}

struct Ticket(i32);

fn unused(mut tickets: Vec<Ticket>) {
    tickets.pop();
}

fn transfer(mut from: Vec<String>, mut to: Vec<Option<String>>) {
    let view = &to;
    to.insert(view.len(), from.pop());
}
