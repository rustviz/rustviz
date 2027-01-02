fn choose(title: String, pages: usize) -> String { title }

fn replace(mut title: String, other: String) {
    title = choose(
        other,
        3,
    );
    let saved = title;
}

fn rename(mut title: String) {
    title = String::from(
        "The Northern Sea",
    );
    let saved = title;
}

fn add(left: i32, right: i32) -> i32 { left + right }
fn count_pages(mut pages: i32, extra: i32) {
    let r = &mut pages;
    let old = &*r;
    *r = add(
        extra,
        2,
    );
    let total = pages;
}
