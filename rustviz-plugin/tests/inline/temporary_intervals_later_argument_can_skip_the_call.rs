fn send(_: &String, _: u8) {}
fn example(flag: bool) {
    send(&String::new(), 1);
    send(&String::new(), if flag { return } else { 2 });
}
