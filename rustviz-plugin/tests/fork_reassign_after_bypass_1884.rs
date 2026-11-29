fn main() {
    let mut text = String::from("original");
    let mut next = String::from("replacement");
    let mut r = &mut text;
    let choose = std::env::args().len() > 1;

    if choose {
        println!("reassigning");
        r = &mut next;
        r.push('!');
    } else {
        r.push('?');
    }
}
