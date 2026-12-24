enum Choice {
    First(String),
    Second(String),
    Neither,
}

fn try_it(items: Vec<Choice>, stop: bool) {
    for item in items {
        let keep = match item {
            Choice::First(text) | Choice::Second(text) if stop && text.is_empty() => {
                continue;
            }
            Choice::First(text) | Choice::Second(text) => text,
            Choice::Neither => {
                continue;
            }
        };
        drop(keep);
    }
}

fn nothing_bound(items: Vec<Option<String>>, stop: bool) {
    for value in items {
        match value {
            Some(_) if stop => {
                continue;
            }
            _ => {}
        }
        drop(value);
    }
}

fn main() {}

fn guarded_result(input: Vec<Result<String, String>>, flag: bool) {
    for x in input {
        match x {
            Ok(t) => {}
            Err(t) if flag => {
                continue;
            }
            _ => {}
        }
        drop(flag);
    }
}

fn shared_target(flag: bool, stop: bool) {
    loop {
        if flag && stop {
            continue;
        } else {
            continue;
        }
    }
}

fn adjacent_closing_braces(value: Option<i32>) {
    loop {
        match value { Some(1) => {}, Some(2) => {}, _ => {
            continue;
        }}
        drop(value);
    }
}
