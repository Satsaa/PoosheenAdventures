//! A number for bytes, long enough that no two things ever share one by chance. Not against anybody who tries.
//!
//! By itself in a file, as build scripts include it.

const fn mix(mut v: u64) -> u64 {
    v = (v ^ v >> 32).wrapping_mul(0xd6e8_feb8_6659_fd93);
    v = (v ^ v >> 32).wrapping_mul(0xd6e8_feb8_6659_fd93);
    v ^ v >> 32
}

pub fn digest(bytes: &[u8]) -> u128 {
    let (mut a, mut b) = (0x9e37_79b9_7f4a_7c15_u64, 0xc2b2_ae3d_27d4_eb4f_u64);
    let mut eat = |word: u64| {
        // Each half sees every word in its own way, and neither forgets any: both steps can be undone.
        a = (a ^ word)
            .wrapping_mul(0xff51_afd7_ed55_8ccd)
            .rotate_left(31);
        b = (b.rotate_left(27) ^ word.wrapping_mul(0xc4ce_b9fe_1a85_ec53))
            .wrapping_mul(0x9fb2_1c65_1e98_df25);
        a ^= a >> 29;
        b ^= b >> 32;
    };
    let (words, rest) = bytes.as_chunks::<8>();
    for w in words {
        eat(u64::from_le_bytes(*w));
    }
    let mut last = [0; 8];
    last[..rest.len()].copy_from_slice(rest);
    eat(u64::from_le_bytes(last));
    eat(bytes.len() as u64);
    u128::from(mix(a ^ b.rotate_left(17))) << 64 | u128::from(mix(b.wrapping_add(mix(a))))
}
