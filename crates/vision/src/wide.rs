//! Hot loops over pixels, compiled twice.

/// Defines functions whose loops the compiler builds once for any CPU and once for those with
/// AVX2, which do twice as much at a time; the first call of each run finds out which this is. Both
/// do the same arithmetic in the same order, so they give the same results to the bit. What such a
/// function calls must be inlined to gain by it.
#[macro_export]
macro_rules! wide {
    ($($(#[$meta:meta])* $vis:vis fn $name:ident($($arg:ident: $type:ty),* $(,)?) $(-> $out:ty)? $body:block)*) => {$(
        $(#[$meta])*
        $vis fn $name($($arg: $type),*) $(-> $out)? {
            #[inline(always)]
            fn any_cpu($($arg: $type),*) $(-> $out)? $body

            #[cfg(target_arch = "x86_64")]
            {
                #[target_feature(enable = "avx2")]
                fn avx2($($arg: $type),*) $(-> $out)? {
                    any_cpu($($arg),*)
                }
                if ::std::arch::is_x86_feature_detected!("avx2") {
                    // SAFETY: the CPU has what it's built for.
                    return unsafe { avx2($($arg),*) };
                }
            }
            any_cpu($($arg),*)
        }
    )*};
}
