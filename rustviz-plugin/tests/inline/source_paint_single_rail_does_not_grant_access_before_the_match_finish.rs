fn run(arg: Option<String>, other: String) {
    let mut v = match arg {
        Some(x) => x,
        None => {
            drop(other);
            return;
        }
    };
    v.clear(); drop(v);
}
