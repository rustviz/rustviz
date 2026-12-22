// The field's declared type is only a name for [u32; 2].
trait Bind { type Data; }
struct Global<T>(T);
impl<T> Bind for Global<T> { type Data = T; }
struct Data { offsets: <Global<[u32; 2]> as Bind>::Data }

fn main() {
    let data = Data { offsets: [1, 2] };
    assert_eq!(data.offsets[0], 1);
}
