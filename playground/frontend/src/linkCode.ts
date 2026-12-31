// "Open in Playground" links: `https://<playground>/#code=<base64url>`.
//
// The link carries the program's UTF-8 bytes in base64url (RFC 4648 §5:
// `-` and `_` instead of `+` and `/`) with no `=` padding. The
// mdbook-rustviz preprocessor links only nonempty examples.
// Keep both ends in sync. See `mdbook-rustviz/src/preprocessor.rs`.

const PREFIX = '#code=';

/** Encode source text as unpadded base64url of its UTF-8 bytes. */
export function encodeCode(code: string): string {
  const bytes = new TextEncoder().encode(code);
  let bin = '';
  for (const b of bytes) bin += String.fromCharCode(b);
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

/** Inverse of `encodeCode`; null if the text is not valid base64url UTF-8. */
export function decodeCode(text: string): string | null {
  if (!/^[A-Za-z0-9_-]*$/.test(text) || text.length % 4 === 1) return null;
  try {
    const std = text.replace(/-/g, '+').replace(/_/g, '/');
    const bin = atob(std + '='.repeat((4 - (std.length % 4)) % 4));
    const bytes = Uint8Array.from(bin, c => c.charCodeAt(0));
    return new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes);
  } catch {
    return null;
  }
}

/** A link needs at least one byte. Spaces and line breaks count. */
export function codeFromHash(hash: string): string | null {
  if (!hash.startsWith(PREFIX) || hash.length === PREFIX.length) return null;
  return decodeCode(hash.slice(PREFIX.length));
}

export function hashForCode(code: string): string {
  return PREFIX + encodeCode(code);
}
