struct Rec { left: String, right: String }
fn f(a: Rec, b: Rec, flag: bool) {
    let message = if flag {
        let Rec {left: message, right: ref text} = a;
        let n = text.len();
        message
    } else {
        let Rec {right: mut message, left: ref text} = b;
        message.push_str(text);
        message
    };
    drop(message);
}
