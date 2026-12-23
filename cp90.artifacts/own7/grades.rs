use std::collections::HashMap;

fn main() {
    let records = vec![("ann", 80), ("bo", 65), ("ann", 95)];
    let mut grades: HashMap<&str, Vec<u32>> = HashMap::new();
    for (name, grade) in &records {
        grades.entry(name).or_default().push(*grade);
    }
    let mut names: Vec<&&str> = grades.keys().collect();
    names.sort();
    for name in names {
        let list = &grades[*name];
        let mean = list.iter().sum::<u32>() / list.len() as u32;
        println!("{name}: {mean}");
    }
    if let Some(list) = grades.get_mut("bo") {
        list.clear();
        list.push(100);
    }
    let best = grades.values().flatten().max();
    println!("{best:?}");
}
