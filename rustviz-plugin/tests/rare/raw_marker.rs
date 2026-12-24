// A marker inside a multiline raw string is part of the value.
// Giving 値 to drop moves it. The hidden helper must occupy no rows.
fn hidden() { } // rustviz: hide
fn main() {
    let note = r#"first
// rustviz: hide
last"#;
    let 値 = String::from(note);
    drop(値);
}
