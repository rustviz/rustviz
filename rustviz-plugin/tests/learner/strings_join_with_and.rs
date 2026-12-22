fn sentence(names: &[String]) -> String {
    let mut result = String::new();
    for (i, name) in names.iter().enumerate() {
        if i > 0 && i == names.len() - 1 {
            result.push_str(" and ");
        } else if i > 0 {
            result += ", ";
        }
        result += name;
    }
    result
}

fn main() {
    let mut names = vec![String::from("Ann"), String::from("Bo")];
    println!("{}", sentence(&names));
    names.push(String::from("Cy"));
    let all = sentence(&names);
    println!("{all} are {} people", names.len());
}
