// Fixed error[E0502]: cannot borrow `diary.entries` as mutable because it is also borrowed as immutable
struct Diary {
    entries: Vec<String>,
}

fn add_entry(diary: &mut Diary, text: &str) -> usize {
    match diary.entries.first() {
        Some(oldest) => println!("since {oldest}"),
        None => println!("first entry"),
    }
    diary.entries.push(text.to_string());
    diary.entries.len()
}

fn main() {
    let mut diary = Diary { entries: Vec::new() };
    add_entry(&mut diary, "moved in");
    let count = add_entry(&mut diary, "painted the door");
    println!("{count}: {:?}", diary.entries);
}
