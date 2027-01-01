#![allow(unused)]

fn done(value: ()) {}

fn nested(mut v: Vec<u8>) {
    {
        v.push(0)
    }
}

fn argument(mut v: Vec<u8>) {
    done({
        v.push(1)
    });
    let after = v;
}

fn word(s: &mut String) {
    {
        s.push_str("")
    }
}

fn result(mut s: String) -> String {
    done({
        s.push_str("!");
    });
    s
}
