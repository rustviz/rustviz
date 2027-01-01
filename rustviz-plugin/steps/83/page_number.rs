fn show_page(bookmark: Option<usize>, pages: usize, new_reader: bool) {
    if let Some(page) = bookmark && page > 0 && page <= pages {
        println!("Continue on page {page}.");
    } else if new_reader || pages > 0 {
        println!("Start at the cover.");
    } else {
        println!("There are no pages yet.");
    }
}

fn main() {
    show_page(Some(13), 72, false);
}
