fn clean_up(cache: Vec<u32>, age: u32, full: bool) {
    match age {
        0 => println!("new cache"),
        days if full && days > 3 => {
            drop(cache);
            println!("cache emptied");
        }
        days => println!("{} entries, {days} days", cache.len()),
    }
    println!("checked");
}
