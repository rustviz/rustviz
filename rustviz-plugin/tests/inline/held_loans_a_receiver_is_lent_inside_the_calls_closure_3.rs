fn main() {
    let mut nums = vec![1, 2, 3, 4];
    let even = nums.extract_if(.., |n| {
        println!("{n}");
        *n % 2 == 0
    });
    println!("{}", even.count());
}
