fn send(_: &String, _: i32) {}
fn ready() {
    send(&String::new(), 0);
}
async fn delayed(c: bool) {
    send(&String::new(), 1);
    if c {
        send(&String::new(), 2);
    }
}
