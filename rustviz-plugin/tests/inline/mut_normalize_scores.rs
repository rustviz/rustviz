struct Report {
    scores: Vec<f64>,
    normalized: bool,
}

fn normalize(report: &mut Report) {
    if report.normalized {
        return;
    }
    let mut highest = 0.0;
    for score in &report.scores {
        if *score > highest {
            highest = *score;
        }
    }
    for score in &mut report.scores {
        *score /= highest;
    }
    report.normalized = true;
}

fn main() {
    let mut report = Report { scores: vec![4.0, 8.0, 6.0], normalized: false };
    normalize(&mut report);
    normalize(&mut report);
    println!("{:?}", report.scores);
}
