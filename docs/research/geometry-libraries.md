# Geometry libraries for M3 (modal state)

Survey made for milestone M3 ([roadmap](../roadmap.md)), 2026-12-06. It answers one
question: which crates the `sim` feature should depend on to compute positions,
arc centres, arc lengths and path lengths, given goals G3 (exact numbers),
G6 (fast), G8 (lean dependencies) and the promise of predictable results.

## What M3 has to compute

| Quantity | Operations | Inputs |
|---|---|---|
| Position after a block | add, replace | `Decimal` words, absolute or incremental |
| Arc centre from `I J K` | add | `Decimal` |
| Arc centre from `R` | square, square root, sign of a side | `Decimal` endpoints and radius |
| Arc radius | square root | `Decimal` |
| Straight length (`G0`, `G1`) | sum of squares, square root | `Decimal` deltas |
| Arc sweep angle | `atan2` of two vectors | centre, endpoints |
| Arc length | radius × sweep; helical: hypot with the normal travel | — |

Everything except the sweep angle is arithmetic on fixed-point decimals plus a
square root. Only the sweep needs a transcendental function.

## The reproducibility problem

`f64::atan2`, `hypot`, `sin` and `cos` in `std` call the platform's C maths
library. Their precision is documented as unspecified, and results are known to
differ between platforms and toolchains in the last bits (Windows CRT, glibc and
macOS libm are different implementations). An arc length rounded to the
dialect's digits can therefore come out different on Linux and Windows when it
lies near a rounding boundary. For a library that promises predictable results
that is a defect, and CI on three operating systems would expose it as flaky
tests.

`f64::sqrt` does not have this problem: IEEE 754 requires it to be correctly
rounded, and `u128::isqrt` (stable since Rust 1.84, checked on our MSRV 1.85) is
exact.

`core::f64::math`, which would put float maths into `core`, is still unstable
(tracking issue rust-lang/rust#137578) and its first cut does not include the
trigonometric functions, so it does not help on MSRV 1.85.

## Candidates

Versions, MSRV and licences from crates.io on 2026-12-06.

| Crate | Version | MSRV | Licence | What it is | Fit |
|---|---|---|---|---|---|
| [`libm`](https://crates.io/crates/libm) | 0.2.16 | 1.63 | MIT | Pure Rust port of musl's maths library; maintained by the Rust project in `compiler-builtins`; no dependencies | **Use.** Same `atan2` bits on every platform |
| [`glam`](https://crates.io/crates/glam) | 0.34.3 | 1.85 | MIT/Apache | f32/f64 vector maths for games | No: vectors are three lines of code here; std maths unless its `libm` feature is set |
| [`kurbo`](https://crates.io/crates/kurbo) | 0.13.1 | 1.85 | MIT/Apache | 2D curves (Béziers, arcs) in f64 | No: 2D only, f64 storage, rendering-oriented API |
| [`lyon_geom`](https://crates.io/crates/lyon_geom) | 1.0.20 | — | MIT/Apache | 2D curves and SVG arcs on `euclid` | No: same as kurbo, plus `euclid` |
| [`euclid`](https://crates.io/crates/euclid) | 0.22.14 | 1.63 | MIT/Apache | Typed 2D/3D points and vectors | No: types without the operations we need |
| [`nalgebra`](https://crates.io/crates/nalgebra) | 0.35.0 | 1.89 | Apache | General linear algebra | No: MSRV above ours, large, Apache-only |
| [`rust_decimal`](https://crates.io/crates/rust_decimal) | 1.43.0 | 1.67 | MIT | 96-bit decimal with optional `sqrt`/trig | No: a second decimal type next to ours (G3); its trig is series-based |
| [`fixed`](https://crates.io/crates/fixed) | 1.31.0 | 1.93 | MIT/Apache | Binary fixed-point | No: binary, so `0.1` is inexact; MSRV 1.93 |
| [`robust`](https://crates.io/crates/robust) | 1.2.0 | — | MIT/Apache | Exact orientation predicates for f64 | No: the side of a chord is exact in integer arithmetic already |
| [`gcode-nom`](https://crates.io/crates/gcode-nom) | 0.7.0 | 1.94 | MIT | G-code parser with arc centres in f64 | No: a different parser, f64, MSRV 1.94; useful only as a cross-check |

No crate computes NC arc geometry on exact decimals; the CNC-specific ones
(gcode-nom, cnccoder, svg2gcode, bulge_gcode) all work in f64 and are generators
or viewers rather than libraries for analysis.

## Decision

1. **Exact integer arithmetic for everything but the sweep angle.** Positions and
   `IJK` centres are `Decimal` sums. Square roots (straight lengths, radius,
   the offset of an `R` centre from the chord) are computed on scaled `u128`
   with `isqrt` and rounded to the requested digits, ties away from zero (as
   nctab's `ROUND_HALF_UP`). Because `⌊√⌊x⌋⌋ = ⌊√x⌋`, flooring divisions
   before the square root keeps the result exact. These results are exact up to
   that rounding, identical on every platform, and need no dependency. A
   product that can exceed 128 bits uses a 256-bit intermediate (two `u128`
   halves); a value that does not fit even then is reported as not measurable
   rather than computed approximately.
2. **`libm` for `atan2`,** behind the `sim` feature only, so that the lexer and
   program store stay dependency-free (G8). Arc length is radius × sweep in f64,
   then rounded to the requested digits, ties away from zero.
3. **No vector or geometry crate for the modal state.** The types M3 needs (a
   point of up to nine axes, a 2D vector in the active plane) are small, `Copy`,
   and specific to NC. nalgebra is planned only for the rotate, mirror and
   scale transforms of M5, in the stable 1.x series on Rust 1.100; see the
   [roadmap](../roadmap.md#toolchain-after-10--rust-1100-and-nalgebra).

## Agreement with nctab

nctab computes the `R` centre and the sweep in Python `float` and rounds with
`Decimal.quantize(…, ROUND_HALF_UP)`; straight lengths use `Decimal.sqrt` (28
significant digits).
After rounding to 3–4 digits both approaches give the same value except when the
exact result lies within one float ulp of a rounding boundary. The differential
test compares rounded values; any disagreement it finds is examined and, if
nclex's exact result is the correct one, recorded in the state specification as
a deliberate difference.

## Sources

- [libm on docs.rs](https://docs.rs/crate/libm/latest) and
  [rust-lang/libm](https://github.com/rust-lang/libm) (archived; development
  moved to `compiler-builtins`)
- [`f64` in the standard library](https://doc.rust-lang.org/nightly/std/primitive.f64.html):
  "Unspecified precision" of the transcendental functions
- [Math precision bug with sine?](https://internals.rust-lang.org/t/math-precision-bug-with-sine/2476)
  (same call, different results across toolchains)
- [core_float_math in the unstable book](https://doc.rust-lang.org/unstable-book/library-features/core-float-math.html),
  tracking issue rust-lang/rust#137578
- [kurbo](https://github.com/linebender/kurbo),
  [lyon_geom](https://docs.rs/lyon_geom),
  [gcode-nom arc module](https://docs.rs/gcode-nom/0.6.3/src/gcode_nom/arc.rs.html)
- crates.io API for versions, MSRV and licences
