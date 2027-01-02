#![allow(unused)]

fn reserved(mut words: Vec<usize>) {
    words.push({
        let words = 1;
        words
    });
}

fn hidden(mut text: String) {
    let pen = &mut text;
    {
        let text = 0;
        let n = text;
    }
    pen.push_str("!");
}

fn shadowed(mut s: String) {
    let r = &mut s;
    let view = &*r;
    {
        let r = 0;
        let n = r;
    }
    println!("{view}");
}

fn result(mut text: String) -> String {
    let done = {
        text.push_str("!")
        // End the call with a semicolon to insert a statement.
    };
    text
}

fn nested(s: &mut String, results: &mut Vec<()>) {
    results.push({
        s.push_str(".")
        // The push is still waiting.
    });
}

fn tail(mut s: String) {
    {
        s.push_str("!")
    }
}
