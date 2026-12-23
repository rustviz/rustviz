use std::num::ParseIntError;
pub struct Different(ParseIntError);
impl From<ParseIntError> for Different {
    fn from(e: ParseIntError) -> Self { Different(e) }
}
pub fn changed(s: &str) -> Result<i32,Different> {
    let n: i32 = s.parse()?;
    Ok(n)
}
pub struct Input;
impl Input { fn parse(self) -> Result<i32,ParseIntError> { Ok(3) } }
pub fn other(a: Input) -> Result<i32,ParseIntError> {
    let b = a.parse()?;
    Ok(b)
}
pub fn same(s: &str) -> Result<i32,ParseIntError> {
    let z: i32 = s.parse()?;
    Ok(z)
}
