fn choose<'a>(x: &'a str, _y: &'a str) -> &'a str { x }

fn f(left: String, right: String) {
    let answer = choose(
        &left,
        &right
    );
    let n = answer.len();
}
