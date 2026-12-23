fn run(v: Vec<String>, b: Box<String>) {
    if let Some(_) = v.last() {
        match &v[..] {
            [] => {}
            [x] => {
                let s = *b;
            }
            [x, rest @ ..] => {
                let t = *b;
            }
        }
    }
}
