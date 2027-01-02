// Run with npx tsx scripts/helpers.test.ts
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const helpers = readFileSync(new URL('../public/ex-assets/helpers.js', import.meta.url), 'utf8');
const numbered = vm.runInNewContext(helpers + '\nnumberedPieces');

function needsNumbers(...links: number[][]) {
  return numbered({
    pieces: Array.from(new Set(links.flat())),
    items: links.map(pieces => ({ pieces })),
  });
}

// One move can underline both ends. Every statement can also refer
// to both ends, even when it mentions them in the opposite order.
assert.equal(needsNumbers([1, 2]), false);
assert.equal(needsNumbers([1, 2], [2, 1]), false);
assert.equal(needsNumbers([1], [1]), false);
assert.equal(needsNumbers([], []), false);

// Now a reader needs to know which links belong to which statement.
assert.equal(needsNumbers([1], [2]), true);
assert.equal(needsNumbers([1, 2], [2]), true);
assert.equal(needsNumbers([1], []), true);
console.log('hover numbers ok');
