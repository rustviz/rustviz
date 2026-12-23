use std::cell::Cell;

struct Page { hits: Cell<u32>, title: String }

fn visit(page: &mut Page, twice: bool) {
    let h = &page.hits;
    if twice {
        page.hits.set(2);
    }
    println!("{}", h.get());
    page.title.clear();
}
