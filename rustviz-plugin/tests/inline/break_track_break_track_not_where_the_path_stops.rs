fn demo(n: u8) -> String {
    let value = match n {
        0 => String::from("even"),
        1 => String::from("odd"),
        _ => panic!("no value"),
    };
    value
}
