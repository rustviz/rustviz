fn two_options(o: Option<String>) {
    let second = Some(String::from("second"));
    let Some(ref s) = o else { return };
    let n = s.len();
}
