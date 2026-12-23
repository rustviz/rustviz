fn find_word(mut pages: Vec<Vec<String>>, start: char) -> usize {
    let mut found = "";
    'pages: for page in &pages {
        for word in page {
            if word.starts_with(start) {
                found = word;
                break 'pages;
            }
        }
    }
    println!("found {found}");
    pages.clear();
    pages.len()
}
