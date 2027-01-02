fn add(first: i32, next: i32) -> i32 { first + next }
fn finish(first: (), next: ()) {}

fn count_pages(mut pages: i32, extra: i32) {
    let r = &mut pages;
    finish(
        (*r = add(
            extra,
            3,
        )
        ),
        (),
    );
}
