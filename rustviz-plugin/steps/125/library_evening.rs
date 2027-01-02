fn next_order() -> Option<String> { None }
fn from_post() -> Option<String> { None }
fn read(book: &String) {}
fn sign(book: &mut String) {}
fn lend(book: String) {}

fn library_evening(tired: bool, full: bool, sunny: bool) {
    let mut guide = String::from("Rust");
    let mut diary = String::new();
    read(&guide);
    let page = &mut diary;
    sign(page);
    while let None = next_order() {
        let note = String::from("open");
        read(&note);
        page.push_str("one more hour");
        match from_post() {
            None => {
                let mut letter = String::new();
                sign(&mut letter);
                if tired {
                    break;
                }
                lend(letter);
            }
            _ => {
                if full {
                    continue;
                }
                page.push_str("a parcel");
            }
        }
        lend(guide);
        guide = String::from("Rust, again");
        if sunny {
            read(&guide);
        }
        read(&note);
    }
    read(&diary);
    diary.push_str("closed");
    let last = guide;
    read(&last);
    lend(last);
    lend(diary);
}
