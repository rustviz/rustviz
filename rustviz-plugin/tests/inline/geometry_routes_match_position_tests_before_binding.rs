// combo: guard + at_bind + range_pat: an @ binding over a range with a guard copies the scalar in the guard while moving a sibling owned field only on guard success
fn route(req: (u16, String), allow_redirect: bool) -> String {
    match req {
        (code @ 300..=399, url) if allow_redirect && code != 304 => url,
        (code @ (300..=319 | 360..=399), url) => format!("blocked-{code}:{url}"),
        (_, url) => url,
    }
}

fn main() {
    let _ = route((304, String::from("/home")), true);
}
