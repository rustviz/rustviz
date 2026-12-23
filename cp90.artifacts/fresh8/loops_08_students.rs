struct Student {
    name: String,
    points: u32,
}

fn main() {
    let mut students = vec![
        Student {
            name: String::from("Ida"),
            points: 48,
        },
        Student {
            name: String::from("Karl"),
            points: 61,
        },
    ];

    for student in &mut students {
        student.points += 5;
    }

    for i in 0..students.len() {
        let student = &students[i];
        if student.points < 60 {
            continue;
        }
        println!("{} passed with {}", student.name, student.points);
    }
    println!("{} students", students.len());
}
