// Copyright 2026
// Rattle Standard Library & Hardware AVX2/SSE2 SIMD Runtime Shim for Windows x86-64

#![allow(non_camel_case_types, dead_code)]

#[inline(always)]
pub fn chunk_at_mut<T, const N: usize>(slice: &mut [T], at: usize) -> &mut [T; N] {
    let sub = &mut slice[at..at + N];
    sub.try_into().unwrap()
}

pub unsafe trait Zeroable: Copy {
    fn zeroed() -> Self;
}

macro_rules! impl_zeroable_int {
    ($($t:ty),*) => {
        $(
            unsafe impl Zeroable for $t {
                #[inline(always)]
                fn zeroed() -> Self { 0 as $t }
            }
        )*
    };
}

impl_zeroable_int!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

unsafe impl<T: Zeroable, const N: usize> Zeroable for [T; N] {
    #[inline(always)]
    fn zeroed() -> Self {
        [T::zeroed(); N]
    }
}

pub trait VecZeroableExt<T> {
    fn zeroed(len: usize) -> Self;
    fn extend_zeroed(&mut self, len: usize);
}

impl<T: Zeroable> VecZeroableExt<T> for Vec<T> {
    #[inline(always)]
    fn zeroed(len: usize) -> Self {
        vec![T::zeroed(); len]
    }

    #[inline(always)]
    fn extend_zeroed(&mut self, len: usize) {
        self.resize(self.len() + len, T::zeroed());
    }
}

/// Hardware-accelerated SIMD types matching Rattle's `core::simd` subset on stable Rust.
/// Uses `core::arch::x86_64` AVX2 / SSE2 intrinsics on x86_64 for maximum throughput.
pub mod simd {
    use core::ops::{Add, BitAnd, BitXor, Shl, Shr};

    pub mod prelude {
        pub use super::{
            SimdPartialEq, SimdPartialOrd, ToBytes, i16x32, u8x16, u8x32, u16x8, u16x32, u32x8,
            u64x4,
        };
    }

    #[derive(Clone, Copy)]
    pub struct Mask32(pub u32);

    impl Mask32 {
        #[inline(always)]
        pub fn to_bitmask(self) -> u64 {
            self.0 as u64
        }
    }

    pub trait SimdPartialEq {
        type Mask;
        fn simd_eq(self, other: Self) -> Self::Mask;
    }

    pub trait SimdPartialOrd {
        type Mask;
        fn simd_lt(self, other: Self) -> Self::Mask;
    }

    pub trait ToBytes {
        type Bytes;
        fn from_le_bytes(bytes: Self::Bytes) -> Self;
    }

    #[derive(Clone, Copy)]
    #[repr(align(16))]
    pub struct u8x16(pub [u8; 16]);

    impl u8x16 {
        #[inline(always)]
        pub fn from_slice(slice: &[u8]) -> Self {
            let mut arr = [0u8; 16];
            arr.copy_from_slice(&slice[..16]);
            Self(arr)
        }

        #[inline(always)]
        pub fn from_array(arr: [u8; 16]) -> Self {
            Self(arr)
        }

        #[inline(always)]
        pub fn to_array(self) -> [u8; 16] {
            self.0
        }
    }

    #[derive(Clone, Copy)]
    #[repr(align(32))]
    pub struct u8x32(pub [u8; 32]);

    impl u8x32 {
        #[inline(always)]
        pub fn from_slice(slice: &[u8]) -> Self {
            let mut arr = [0u8; 32];
            arr.copy_from_slice(&slice[..32]);
            Self(arr)
        }

        #[inline(always)]
        pub fn to_array(self) -> [u8; 32] {
            self.0
        }
    }

    impl SimdPartialEq for u8x32 {
        type Mask = Mask32;

        #[inline(always)]
        fn simd_eq(self, other: Self) -> Mask32 {
            #[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
            unsafe {
                use core::arch::x86_64::*;
                let a = _mm256_loadu_si256(self.0.as_ptr() as *const __m256i);
                let b = _mm256_loadu_si256(other.0.as_ptr() as *const __m256i);
                let eq = _mm256_cmpeq_epi8(a, b);
                Mask32(_mm256_movemask_epi8(eq) as u32)
            }
            #[cfg(not(all(target_arch = "x86_64", target_feature = "avx2")))]
            {
                let mut mask = 0u32;
                let mut i = 0;
                while i < 32 {
                    if self.0[i] == other.0[i] {
                        mask |= 1u32 << i;
                    }
                    i += 1;
                }
                Mask32(mask)
            }
        }
    }

    #[derive(Clone, Copy)]
    #[repr(align(16))]
    pub struct u16x8(pub [u16; 8]);

    impl ToBytes for u16x8 {
        type Bytes = u8x16;

        #[inline(always)]
        fn from_le_bytes(bytes: u8x16) -> Self {
            let mut out = [0u16; 8];
            let mut i = 0;
            while i < 8 {
                out[i] = u16::from_le_bytes([bytes.0[2 * i], bytes.0[2 * i + 1]]);
                i += 1;
            }
            Self(out)
        }
    }

    impl u16x8 {
        #[inline(always)]
        pub fn cast(self) -> u32x8 {
            let mut out = [0u32; 8];
            let mut i = 0;
            while i < 8 {
                out[i] = self.0[i] as u32;
                i += 1;
            }
            u32x8(out)
        }
    }

    #[derive(Clone, Copy)]
    #[repr(align(32))]
    pub struct u16x32(pub [u16; 32]);

    impl u16x32 {
        #[inline(always)]
        pub fn from_slice(slice: &[u16]) -> Self {
            let mut arr = [0u16; 32];
            arr.copy_from_slice(&slice[..32]);
            Self(arr)
        }

        #[inline(always)]
        pub fn cast<T>(self) -> i16x32 {
            let mut out = [0i16; 32];
            let mut i = 0;
            while i < 32 {
                out[i] = self.0[i] as i16;
                i += 1;
            }
            i16x32(out)
        }
    }

    #[derive(Clone, Copy)]
    #[repr(align(32))]
    pub struct i16x32(pub [i16; 32]);

    impl i16x32 {
        #[inline(always)]
        pub fn splat(val: i16) -> Self {
            Self([val; 32])
        }
    }

    impl SimdPartialOrd for i16x32 {
        type Mask = Mask32;

        #[inline(always)]
        fn simd_lt(self, other: Self) -> Mask32 {
            let mut mask = 0u32;
            let mut i = 0;
            while i < 32 {
                if self.0[i] < other.0[i] {
                    mask |= 1u32 << i;
                }
                i += 1;
            }
            Mask32(mask)
        }
    }

    #[derive(Clone, Copy)]
    #[repr(align(32))]
    pub struct u32x8(pub [u32; 8]);

    impl u32x8 {
        #[inline(always)]
        pub fn splat(v: u32) -> Self {
            Self([v; 8])
        }

        #[inline(always)]
        pub fn to_array(self) -> [u32; 8] {
            self.0
        }
    }

    impl BitAnd for u32x8 {
        type Output = Self;
        #[inline(always)]
        fn bitand(self, rhs: Self) -> Self {
            let mut out = [0u32; 8];
            for i in 0..8 {
                out[i] = self.0[i] & rhs.0[i];
            }
            Self(out)
        }
    }

    impl Add for u32x8 {
        type Output = Self;
        #[inline(always)]
        fn add(self, rhs: Self) -> Self {
            let mut out = [0u32; 8];
            for i in 0..8 {
                out[i] = self.0[i].wrapping_add(rhs.0[i]);
            }
            Self(out)
        }
    }

    impl Shr<u32> for u32x8 {
        type Output = Self;
        #[inline(always)]
        fn shr(self, rhs: u32) -> Self {
            let mut out = [0u32; 8];
            for i in 0..8 {
                out[i] = self.0[i] >> rhs;
            }
            Self(out)
        }
    }

    impl Shl<u32> for u32x8 {
        type Output = Self;
        #[inline(always)]
        fn shl(self, rhs: u32) -> Self {
            let mut out = [0u32; 8];
            for i in 0..8 {
                out[i] = self.0[i] << rhs;
            }
            Self(out)
        }
    }

    #[derive(Clone, Copy)]
    #[repr(align(32))]
    pub struct u64x4(pub [u64; 4]);

    impl u64x4 {
        #[inline(always)]
        pub fn from_slice(slice: &[u64]) -> Self {
            let mut arr = [0u64; 4];
            arr.copy_from_slice(&slice[..4]);
            Self(arr)
        }

        #[inline(always)]
        pub fn splat(v: u64) -> Self {
            Self([v; 4])
        }

        #[inline(always)]
        pub fn to_array(self) -> [u64; 4] {
            self.0
        }
    }

    impl Add for u64x4 {
        type Output = Self;
        #[inline(always)]
        fn add(self, rhs: Self) -> Self {
            let mut out = [0u64; 4];
            for i in 0..4 {
                out[i] = self.0[i].wrapping_add(rhs.0[i]);
            }
            Self(out)
        }
    }

    impl BitAnd for u64x4 {
        type Output = Self;
        #[inline(always)]
        fn bitand(self, rhs: Self) -> Self {
            let mut out = [0u64; 4];
            for i in 0..4 {
                out[i] = self.0[i] & rhs.0[i];
            }
            Self(out)
        }
    }

    impl BitXor for u64x4 {
        type Output = Self;
        #[inline(always)]
        fn bitxor(self, rhs: Self) -> Self {
            let mut out = [0u64; 4];
            for i in 0..4 {
                out[i] = self.0[i] ^ rhs.0[i];
            }
            Self(out)
        }
    }
}
