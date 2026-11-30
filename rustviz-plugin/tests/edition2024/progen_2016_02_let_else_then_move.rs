enum Choice {
    Match(String),
    Miss(String),
}

fn take_gen<T>(_t: T) {}

fn consume(o: Choice) {
    let Choice::Match(x) = &o else {
        return;
    };
    take_gen(o);
    return;
}
