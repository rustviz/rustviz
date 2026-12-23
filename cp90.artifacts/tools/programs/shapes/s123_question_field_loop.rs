struct Form {
    age: String,
    checked: bool,
}

fn check_age(form: &mut Form) -> Result<u8, std::num::ParseIntError> {
    let age = form.age.trim();
    if age.is_empty() {
        return Ok(0);
    }
    let years = age.parse::<u8>()?;
    form.checked = true;
    Ok(years)
}
