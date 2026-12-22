fn main() {
    let mut cached: Option<String> = None;
    let fresh = true;
    if fresh {
        let page = cached.insert(String::from("home"));
        page.push_str(".html");
        println!("made {page}");
    } else {
        println!("keep the cache");
    }
    let Some(page) = cached else {
        return;
    };
    println!("{page}");
}
