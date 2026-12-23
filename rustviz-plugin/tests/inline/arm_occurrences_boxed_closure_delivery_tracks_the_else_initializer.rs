fn f(x: String, flag: bool) {
    let choose = if flag {
        let x = x;
        let owned = move |mut x: String| { x.push('a'); x };
        Box::new(owned) as Box<dyn Fn(String) -> String>
    } else {
        let mut x = x;
        x.push('b');
        Box::new(move |x: String| x)
    };
    drop(choose(String::new()));
}
