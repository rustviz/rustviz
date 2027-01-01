fn add(first: i32, next: i32) -> i32 { first + next }
fn finish(first: (), next: ()) {}

fn count_pages(shorter: bool, mut pages: i32, extra: i32) {
    let r = &mut pages;
    if shorter {
        finish(
            *r = add(
                extra,
                2,
            ),
            (),
        );
    } else {
        *r += add(
            extra,
            3,
        );
    }
    let read = pages;
}

fn choose(first: bool, mut pages: i32, mut extra: i32) {
    let r = if first {
        &mut pages
    } else {
        &mut extra
    };
    let read = pages;
}
