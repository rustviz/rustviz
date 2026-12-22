fn main() {
    let mut notes = Vec::new();
    let mut lesson = |topic: &str| {
        let mut note = |text: &str| notes.push(format!("{topic}: {text}"));
        note("start");
        if topic != "loops" {
            note("exercise");
        }
        note("end");
    };
    lesson("loops");
    lesson("enums");
    println!("{}", notes.len());
}
