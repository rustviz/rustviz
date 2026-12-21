fn consume<T>(_: T) {}

fn nested(first: bool, second: bool) {
    let value = String::from("text");
    if first {
    } else if second {
        consume(value);
    } else {
        let _r = &first;
    }
}
