fn f(flag: bool) {
    let read = if flag {
        let msg = String::from("left");
        Box::new(move || msg.len()) as Box<dyn Fn() -> usize>
    } else {
        let msg = String::from("right");
        Box::new(move || msg.len())
    };
    let n = read();
}
