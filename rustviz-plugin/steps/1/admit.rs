#![allow(unused)]

type Text = String;

fn keep(s: Text, n: i32, b: bool, u: ()) -> Text {
    s
}

fn refill(mut s: Text, n: i32) -> String {
    let answer: Text;
    answer = keep(s, n, true, ());
    s = String::from("ready");
    answer
}

fn nothing() {}
