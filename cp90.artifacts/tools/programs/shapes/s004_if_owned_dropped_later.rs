fn check_stock(items: Vec<String>, wanted: usize) -> bool {
    let report = format!("{} items", items.len());
    if wanted == 0 {
        return true;
    }
    if items.len() < wanted {
        println!("{report}");
        return false;
    }
    true
}
