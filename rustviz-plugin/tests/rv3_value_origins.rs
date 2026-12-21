struct Pair {
    left: String,
    right: String,
}

enum Message {
    Write { body: String, code: u32 },
    Pair(String, String),
}

fn identity(s: String) -> String { s }
fn consume(pair: (String, String)) { drop(pair); }
fn returned_tuple(s: String) -> (String, usize) { (s, 1) }

fn main() {
    let p = Pair {
        left: identity(String::from("left")),
        right: String::from("right"),
    };
    let o = Some(p.left);
    if let Some(s) = o { drop(s); }
    let message = Message::Write { body: p.right, code: 1 };
    match message {
        Message::Write { body, code } => { drop(body); println!("{code}"); }
        Message::Pair(_, _) => {}
    }
    let a = String::from("a");
    let b = String::from("b");
    consume((a, b));
    let nested = identity(identity(String::from("nested")));
    drop(nested);
    let returned = returned_tuple(String::from("returned"));
    drop(returned);
    let pair = Message::Pair(String::from("one"), String::from("two"));
    if let Message::Pair(first, second) = pair {
        consume((first, second));
    }
    let f = |s: String| drop(s);
    let arg = String::from("closure argument");
    f(arg);
}

enum Choice { Left(i32), Right(i32) }
fn alternatives(choice: Choice) -> i32 {
    match choice {
        Choice::Left(value) | Choice::Right(value) => {
            value
        }
    }
}
