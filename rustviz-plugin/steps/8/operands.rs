#![allow(unused)]

fn first(x: String, y: String) -> String { x }

fn deliver(mut x: String, y: String, old: String) {
    x = first({
        let a = old;
        x
    }, {
        let b = y;
        x = String::from("new");
        b
    });
    {
        let c = String::from("c");
        x
    };
}

fn empty() {}

fn inside(a: ()) {
    let b = {
        empty()
    };
    {
        let a = ();
        a
    }
}

fn pass(s: String) -> String { s }

fn end_before_call(s: String) -> String {
    pass(pass({ let t = s; t }))
}

fn end_between_calls() -> String {
    pass({ let t = 5; pass(String::from("s")) })
}
