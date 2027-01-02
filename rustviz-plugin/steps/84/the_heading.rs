#![allow(unused)]
fn heading(mut page: String, query: String) {
    let line = page.trim_start_matches(&query);
    let saved = query;
    println!("{line}");
    page.clear();
}

fn match_first(page: &str, query: &str) -> bool {
    page.starts_with(query) && page.trim_start_matches(query).len() > 2
}

fn move_query(mut page: String, mut query: String) {
    let line = page.trim_end_matches(&query);
    query.clear();
    println!("{line}");
    page.clear();
}
