fn send(v:Vec<String>)->usize { v.len() }
fn f(maybe:Option<String>)->Option<usize> {
    let a = send(vec![String::from("ready")]);
    let b = send(vec![String::from("early"), maybe?]);
    Some(a+b)
}
