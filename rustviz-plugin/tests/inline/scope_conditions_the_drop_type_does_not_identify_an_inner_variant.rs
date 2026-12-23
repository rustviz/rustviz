fn f(b: bool) {
    let a = Some(None::<String>);
    let t = if b { None } else { Some(String::from("go")) };
}
