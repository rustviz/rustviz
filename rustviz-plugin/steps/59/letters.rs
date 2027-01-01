#![allow(unused)]

fn mail(draft: String) {}

fn send(ready: bool, draft: String) {
    if ready {
        mail(draft);
    }
    let draft = String::new();
    mail(draft);
}

fn reply(draft: String, shorter: bool) {
    if shorter {
        let draft = draft.len();
        println!("{draft}");
    }
    mail(draft);
}

fn twice(ready: bool, draft: String) {
    let draft = if ready {
        let draft = draft.clone();
        draft
    } else {
        draft
    };
    mail(draft);
}

fn three(n: u8, draft: String) {
    let other;
    match n {
        1 => {
            other = draft;
            mail(other);
        }
        2 => other = String::new(),
        _ => mail(draft),
    }
    let other = 4;
    println!("{other}");
}
