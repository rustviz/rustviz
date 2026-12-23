fn main() {
    let note = String::from("milk");
    let job = || {
        let sent = note;
        println!("{sent}");
    };
    job();
}
