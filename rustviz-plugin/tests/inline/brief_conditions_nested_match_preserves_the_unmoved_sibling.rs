struct Box2 { left: String, right: String }
fn maybe_steal(b: Box2, a: bool, c: bool) -> (Option<String>, String) {
    let stolen = match a {
        true => match c {
            true => Some(b.left),
            false => None,
        },
        false => None,
    };
    (stolen, b.right)
}
