// A link can select a menu entry even with extra space at the ends
// of its lines. This comparison is only for naming the example. Even
// a single trailing space in a Rust literal can change its type.
export function sameMenuEntry(left: string, right: string): boolean {
  const label = (s: string) => s.replace(/[ \t]+$/gm, '');
  return label(left) === label(right);
}
