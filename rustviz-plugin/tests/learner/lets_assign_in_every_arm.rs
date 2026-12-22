// Fixed error[E0381]: used binding `grade` is possibly-uninitialized
fn main() {
    let score = 71;
    let grade;
    match score {
        90..=100 => grade = String::from("great"),
        50..90 => {
            println!("not bad");
            grade = format!("passed with {score}");
        }
        _ => grade = String::from("again"),
    }
    println!("{grade}");
    let report = vec![grade];
    println!("{}", report.len());
}
