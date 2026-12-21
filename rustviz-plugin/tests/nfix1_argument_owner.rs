// nfix1 (F5): an argument is passed to the call that takes it, never to the
// receiver expression (`v[0]`); an operator keeps its expression.
pub fn index_receiver(mut v: Vec<String>) -> Vec<String> {
    let copy = v[1].clone();
    v[0].push_str(&copy);
    v
}

pub fn operator_operand(s1: String, s2: String) -> String {
    let s3 = s1 + &s2;
    s3
}

pub fn compound(mut v: Vec<String>, t: String) -> Vec<String> {
    v[0] += &t;
    v
}

pub fn method_chain(mut v: Vec<String>, t: String) -> Vec<String> {
    v.last_mut().unwrap().push_str(&t);
    v
}
