fn length(opt: &mut Option<Box<String>>, flag: bool) -> usize {
    let view: Option<&str> = opt.as_deref().map(|s| s.as_str());
    let n = if flag {
        view.map_or(0, |s| s.len())
    } else {
        0
    };
    let _old = opt.replace(Box::new(String::from("next")));
    n
}
