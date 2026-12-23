fn send(_: &String, _: i32) {}
fn f() {
    send(&String::new(), 0);
    let _fut = async {
        send(&String::new(), 1);
    };
}
