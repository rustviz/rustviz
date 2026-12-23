fn run(mut a: Option<String>, b: Option<String>) -> String {
    'outer: loop {
        let f = String::from("none");
        let Some(x) = a.take() else {
            break 'outer f;
        };
        let Some(y) = b else {
            break 'outer x;
        };
        break 'outer format!("{x}-{y}");
    }
}
