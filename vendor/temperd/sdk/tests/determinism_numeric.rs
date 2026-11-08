//! Golden numeric encodings and streaming boundaries for replay compatibility.

#![cfg(test)]

use core::hash::{BuildHasher as _, Hasher as _};
use temper_sdk::determinism::{
    collections::FixedState, rand::Random as _, scope, Config, Entropy, SystemClock,
};

/// Numerator/IEEE-bit pairs recorded from the original 24-bit float mapping.
const F32_CASES: &[(u32, u32)] = &[
    (0, 0x0000_0000),
    (1, 0x3380_0000),
    (2, 0x3400_0000),
    (3, 0x3440_0000),
    (1_023, 0x387f_c000),
    (1_024, 0x3880_0000),
    (1_025, 0x3880_2000),
    (0x7f_ffff, 0x3eff_fffe),
    (0x80_0000, 0x3f00_0000),
    (0x80_0001, 0x3f00_0001),
    (0xff_fffe, 0x3f7f_fffe),
    (0xff_ffff, 0x3f7f_ffff),
];

/// Numerator/IEEE-bit pairs recorded from the original 53-bit float mapping.
const F64_CASES: &[(u64, u64)] = &[
    (0, 0x0000_0000_0000_0000),
    (1, 0x3ca0_0000_0000_0000),
    (2, 0x3cb0_0000_0000_0000),
    (3, 0x3cb8_0000_0000_0000),
    (1_023, 0x3d3f_f800_0000_0000),
    (1_024, 0x3d40_0000_0000_0000),
    (1_025, 0x3d40_0400_0000_0000),
    (0xf_ffff_ffff_ffff, 0x3fdf_ffff_ffff_fffe),
    (0x10_0000_0000_0000, 0x3fe0_0000_0000_0000),
    (0x10_0000_0000_0001, 0x3fe0_0000_0000_0001),
    (0x1f_ffff_ffff_fffe, 0x3fef_ffff_ffff_fffe),
    (0x1f_ffff_ffff_ffff, 0x3fef_ffff_ffff_ffff),
];

/// A fixed byte prefix for testing the public byte-to-value mapping.
#[derive(Debug)]
struct FixedBytes([u8; 16]);

impl FixedBytes {
    /// Encode a controlled word without using host-endian conversions.
    fn word(word: u64) -> Self {
        let mut bytes = [0; 16];
        for (byte, shift) in bytes.iter_mut().zip((0..64).step_by(8)) {
            *byte = u8::try_from(word.wrapping_shr(shift) & 0xff).unwrap();
        }
        Self(bytes)
    }
}

impl Entropy for FixedBytes {
    fn fill(&self, dst: &mut [u8]) {
        assert!(dst.len() <= self.0.len());
        for (output, input) in dst.iter_mut().zip(self.0) {
            *output = input;
        }
    }
}

#[test]
fn integer_encodings_preserve_width_and_sign() {
    let bytes = FixedBytes([
        0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32, 0x10, 0xff, 0xee, 0xdd, 0xcc, 0xbb, 0xaa, 0x99,
        0x88,
    ]);
    assert_eq!(u8::draw(&bytes), 254_u8);
    assert_eq!(i8::draw(&bytes), -2_i8);
    assert_eq!(u16::draw(&bytes), 56_574_u16);
    assert_eq!(i16::draw(&bytes), -8_962_i16);
    assert_eq!(u32::draw(&bytes), 2_562_383_102_u32);
    assert_eq!(i32::draw(&bytes), -1_732_584_194_i32);
    assert_eq!(u64::draw(&bytes), 1_167_088_121_787_636_990_u64);
    assert_eq!(i64::draw(&bytes), 1_167_088_121_787_636_990_i64);
    assert_eq!(
        u128::draw(&bytes),
        181_572_891_734_806_641_531_485_104_122_684_431_614_u128
    );
    assert_eq!(
        i128::draw(&bytes),
        -158_709_475_186_131_821_931_889_503_309_083_779_842_i128
    );
    let expected_unsigned = match usize::BITS {
        16 => u64::from(u16::draw(&bytes)),
        32 => u64::from(u32::draw(&bytes)),
        64 => u64::draw(&bytes),
        bits => panic!("unexpected pointer width: {bits}"),
    };
    let expected_signed = match isize::BITS {
        16 => i64::from(i16::draw(&bytes)),
        32 => i64::from(i32::draw(&bytes)),
        64 => i64::draw(&bytes),
        bits => panic!("unexpected pointer width: {bits}"),
    };
    assert_eq!(
        usize::draw(&bytes),
        usize::try_from(expected_unsigned).unwrap()
    );
    assert_eq!(
        isize::draw(&bytes),
        isize::try_from(expected_signed).unwrap()
    );
}

#[test]
fn f32_mapping_preserves_exact_bits_at_boundaries() {
    for &(numerator, expected) in F32_CASES {
        let source = FixedBytes::word(u64::from(numerator.wrapping_shl(8)));
        assert_eq!(f32::draw(&source).to_bits(), expected, "{numerator}");
    }
}

#[test]
fn f64_mapping_preserves_exact_bits_at_boundaries() {
    for &(numerator, expected) in F64_CASES {
        let source = FixedBytes::word(numerator.wrapping_shl(11));
        assert_eq!(f64::draw(&source).to_bits(), expected, "{numerator}");
    }
}

#[test]
fn hash_writes_preserve_every_partition_of_a_multiword_input() {
    let input: Vec<u8> = (0..=128).collect();
    let state = FixedState::new();
    for length in 0..=input.len() {
        let (bytes, _) = input.split_at(length);
        let mut whole = state.build_hasher();
        whole.write(bytes);
        for split in 0..=length {
            let (first, second) = bytes.split_at(split);
            let mut divided = state.build_hasher();
            divided.write(first);
            divided.write(second);
            assert_eq!(
                whole.finish(),
                divided.finish(),
                "length={length}, split={split}"
            );
        }
    }
}

#[test]
fn public_constructors_and_scope_infer_types() {
    let _clock = SystemClock::new();
    let value: u32 = scope(Config::seeded(1), || 42);
    assert_eq!(value, 42);
}
