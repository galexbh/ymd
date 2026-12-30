//! What a WebSocket server has to answer to the key that it was given (RFC 6455): that key and a
//! fixed text, through SHA-1. It proves that the other end understood the question, and nothing
//! else: it is no secret, and nothing here trusts SHA-1 with one.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;

const FIXED: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// What has to come in `Sec-WebSocket-Accept`.
pub fn accept(key: &str) -> String {
    STANDARD.encode(sha1(format!("{key}{FIXED}").as_bytes()))
}

/// SHA-1, as FIPS 180-4 has it.
fn sha1(text: &[u8]) -> [u8; 20] {
    let mut hash: [u32; 5] = [
        0x6745_2301,
        0xefcd_ab89,
        0x98ba_dcfe,
        0x1032_5476,
        0xc3d2_e1f0,
    ];
    let bits = u64::try_from(text.len())
        .unwrap_or(u64::MAX)
        .wrapping_mul(8);
    let mut whole = text.to_vec();
    whole.push(0x80);
    // Until there is place for how long it is, at the end of a block of 64.
    let filled = (whole.len() + 8).next_multiple_of(64) - 8;
    whole.resize(filled, 0);
    whole.extend(bits.to_be_bytes());
    let (words, _) = whole.as_chunks::<4>();
    let (blocks, _) = words.as_chunks::<16>();
    for block in blocks {
        // Only the last 16 are ever needed.
        let mut last = block.map(u32::from_be_bytes);
        let [mut a, mut b, mut c, mut d, mut e] = hash;
        for round in 0..80 {
            let [first, _, third, _, _, _, _, _, ninth, _, _, _, _, fourteenth, _, _] = last;
            let next = (first ^ third ^ ninth ^ fourteenth).rotate_left(1);
            let (mixed, constant) = match round {
                0..20 => ((b & c) | (!b & d), 0x5a82_7999_u32),
                20..40 => (b ^ c ^ d, 0x6ed9_eba1),
                40..60 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let sum = a
                .rotate_left(5)
                .wrapping_add(mixed)
                .wrapping_add(e)
                .wrapping_add(constant)
                .wrapping_add(first);
            (a, b, c, d, e) = (sum, a, b.rotate_left(30), c, d);
            last.rotate_left(1);
            let [.., end] = &mut last;
            *end = next;
        }
        for (hash, more) in hash.iter_mut().zip([a, b, c, d, e]) {
            *hash = hash.wrapping_add(more);
        }
    }
    let mut bytes = [0; 20];
    for (four, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(hash) {
        *four = word.to_be_bytes();
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn it_answers_as_the_rfc_says() {
        let key = "dGhlIHNhbXBsZSBub25jZQ==";
        assert_eq!(accept(key), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }

    /// Those of FIPS 180, and lengths on both sides of a block.
    #[test]
    fn it_is_sha_1() {
        let long = "a".repeat(1_000_000);
        for (text, hash) in [
            ("", "da39a3ee5e6b4b0d3255bfef95601890afd80709"),
            ("abc", "a9993e364706816aba3e25717850c26c9cd0d89d"),
            (
                "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "84983e441c3bd26ebaae4aa1f95129e5e54670f1",
            ),
            (&long, "34aa973cd4c4daa4f61eeb2bdbad27316534016f"),
            (&long[..55], "c1c8bbdc22796e28c0e15163d20899b65621d65a"),
            (&long[..64], "0098ba824b5c16427bd7a1122a5a442a25ec644d"),
        ] {
            assert_eq!(hex(&sha1(text.as_bytes())), hash, "{}", text.len());
        }
    }
}
