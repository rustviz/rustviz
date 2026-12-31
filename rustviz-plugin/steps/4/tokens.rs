#![allow(unused)]

fn nested(mut u: ()) {
    u
    = (
        u = ());
}

fn literal() -> i32 {
    (
        -42
    )
}

fn spelling(r#type: String, θ: i32) -> String {
    let r#ordinary = θ;
    let 文字 = String::from("< & >");
    /* 🦀 */ let answer = r#type;
    answer
}
