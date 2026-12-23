fn fetch(x: &mut (String, String), flag: bool) -> Option<&mut (String, String)> {
    if flag { Some(x) } else { None }
}
fn f(c: &mut (String, String), flag: bool) -> Option<()> {
    fetch(c, flag)?.1 = String::new();
    Some(())
}
