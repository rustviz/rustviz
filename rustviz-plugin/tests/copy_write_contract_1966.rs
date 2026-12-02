// MIR distinguishes the bool copied into Packet from a copy of Packet.
struct Packet {
    flag: bool,
    text: String,
}
fn main() {
    let old = Packet { flag: true, text: String::from("old") };
    let new = Packet { text: String::from("new"), ..old };
    let mut count = 1;
    let r = &mut count;
    *r = 2;
    *r += 3;
    let mut text = String::from("before");
    let slot = &mut text;
    *slot = String::from("after");
    let mut values = vec![String::from("element")];
    let xs = &mut values;
    xs[0] = String::from("replacement");
    println!("{} {} {} {} {:?}", new.flag, new.text, count, text, values);
}

fn retargeted_item() {
    let mut values = [1];
    let mut other = 7;
    for mut item in &mut values {
        let alias = &mut item;
        *alias = &mut other;
        *item += 1;
    }
    assert_eq!(values, [1]);
    assert_eq!(other, 8);
}
