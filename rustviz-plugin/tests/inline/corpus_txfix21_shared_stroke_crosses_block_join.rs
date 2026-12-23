fn demo(choice: Option<bool>) {
    let a = String::new();
    let b = String::new();
    let mut r = &a;
    'out: {
        let Some(true) = choice else {
            r = &b;
            break 'out;
        };
    }
    println!("{r}");
}
