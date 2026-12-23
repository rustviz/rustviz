fn finish(report: String, keep: bool) {
    let size = report.len();
    if keep {
        println!("keeping {report}");
    } else {
        drop(report);
        println!("thrown away");
    }
    println!("{size} bytes");
}
