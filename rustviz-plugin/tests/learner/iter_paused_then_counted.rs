fn main() {
    let mut chapters = vec![String::from("Start"), String::from("Storm"), String::from("End")];
    let mut reading = chapters.iter();
    while let Some(chapter) = reading.next() {
        println!("read {chapter}");
        if chapter == "Storm" {
            break;
        }
    }
    let unread = reading.count();
    chapters.push(String::from("Epilogue"));
    println!("{unread} unread of {}", chapters.len() - 1);
}
