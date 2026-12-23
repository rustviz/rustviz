fn f<'a>(a: &'a mut String, b: &'a mut String, choose: bool) -> &'a mut String {
    let r = if choose {
        let r = &mut *a;
        r
    } else {
        let r = &mut *b;
        r
    };
    r
}
