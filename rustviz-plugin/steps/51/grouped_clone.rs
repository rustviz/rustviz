#![allow(unused)]

fn append(mut text: String) {
    (text.push_str(
        &text.clone()
    )
    );
    let next = text;
}
