/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#![crate_name = "cssparser"]
#![no_std]
// Hi5OS vendored fork (MPL-2.0, see ../LICENSE and ../MODIFICATIONS.md):
// no_std + alloc port of cssparser 0.38.0.
#![crate_type = "rlib"]
#![cfg_attr(feature = "bench", feature(test))]
#![deny(missing_docs)]

/*!

Implementation of [CSS Syntax Module Level 3](https://drafts.csswg.org/css-syntax/) for Rust.

# Input

Everything is based on `Parser` objects, which borrow a `&str` input.
If you have bytes (from a file, the network, or something)
and want to support character encodings other than UTF-8,
see the `stylesheet_encoding` function,
which can be used together with rust-encoding or encoding-rs.

# Conventions for parsing functions

* Take (at least) a `input: &mut cssparser::Parser` parameter
* Return `Result<_, ()>`
* When returning `Ok(_)`,
  the function must have consumed exactly the amount of input that represents the parsed value.
* When returning `Err(())`, any amount of input may have been consumed.

As a consequence, when calling another parsing function, either:

* Any `Err(())` return value must be propagated.
  This happens by definition for tail calls,
  and can otherwise be done with the `?` operator.
* Or the call must be wrapped in a `Parser::try` call.
  `try` takes a closure that takes a `Parser` and returns a `Result`,
  calls it once,
  and returns itself that same result.
  If the result is `Err`,
  it restores the position inside the input to the one saved before calling the closure.

Examples:

```rust,ignore
// 'none' | <image>
fn parse_background_image(context: &ParserContext, input: &mut Parser)
                                    -> Result<Option<Image>, ()> {
    if input.try_parse(|input| input.expect_ident_matching("none")).is_ok() {
        Ok(None)
    } else {
        Image::parse(context, input).map(Some)  // tail call
    }
}
```

```rust,ignore
// [ <length> | <percentage> ] [ <length> | <percentage> ]?
fn parse_border_spacing(_context: &ParserContext, input: &mut Parser)
                          -> Result<(LengthOrPercentage, LengthOrPercentage), ()> {
    let first = LengthOrPercentage::parse?;
    let second = input.try_parse(LengthOrPercentage::parse).unwrap_or(first);
    (first, second)
}
```

*/

#[allow(unused)]
extern crate alloc;

pub use crate::cow_rc_str::CowRcStr;
pub use crate::from_bytes::{EncodingSupport, stylesheet_encoding};
#[doc(hidden)]
pub use crate::macros::_cssparser_internal_to_lowercase;
pub use crate::nth::parse_nth;
pub use crate::parser::{BasicParseError, BasicParseErrorKind, ParseError, ParseErrorKind};
pub use crate::parser::{Delimiter, Delimiters, Parser, ParserState};
pub use crate::rules_and_declarations::{AtRuleParser, QualifiedRuleParser};
pub use crate::rules_and_declarations::{DeclarationParser, RuleBodyItemParser, RuleBodyParser};
pub use crate::rules_and_declarations::{StyleSheetParser, parse_one_rule};
pub use crate::rules_and_declarations::{parse_important, parse_one_declaration};
pub use crate::serializer::{CssStringWriter, ToCss, TokenSerializationType};
pub use crate::serializer::{serialize_identifier, serialize_name, serialize_string};
pub use crate::tokenizer::{SourceLocation, SourcePosition, Token};
pub use crate::unicode_range::UnicodeRange;

#[cfg(feature = "fast_match_byte")]
pub use cssparser_macros::match_byte;

#[cfg(not(feature = "fast_match_byte"))]
#[macro_use]
mod mac {
    /// Expand a TokenStream corresponding to the `match_byte` macro.
    ///
    /// ## Example
    ///
    /// ```rust,ignore
    /// match_byte! { tokenizer.next_byte_unchecked(),
    ///     b'a'..b'z' => { ... }
    ///     b'0'..b'9' => { ... }
    ///     b'\n' | b'\\' => { ... }
    ///     foo => { ... }
    ///  }
    ///  ```
    ///
    #[macro_export]
    macro_rules! match_byte {
      ($value:expr, $($rest:tt)* ) => {
          match $value {
              $(
                  $rest
              )+
          }
      };
  }
}

// Re-exporting phf here means that the crate using the ascii_case_insensitive_phf_map macro do
// do not have to depend on phf directly.
#[cfg(feature = "fast_match_color")]
#[doc(hidden)]
pub use phf as _cssparser_internal_phf;

#[macro_use]
mod macros;

mod rules_and_declarations;
mod tokenizer;

pub mod color;
mod cow_rc_str;
mod from_bytes;
mod nth;
mod parser;
mod serializer;
mod unicode_range;


// Hi5OS no_std port helpers (std float methods are unavailable in core).
pub(crate) fn trunc_f32(v: f32) -> f32 {
    if !v.is_finite() || v == 0.0 {
        return v;
    }
    let i = v as i64 as f32;
    // For |v| >= 2^63 the cast saturates; such values are already integral.
    if v.abs() >= 9.223_372e18 {
        v
    } else {
        i
    }
}
pub(crate) fn round_f32(v: f32) -> f32 {
    if !v.is_finite() {
        return v;
    }
    let t = trunc_f32(v);
    let frac = v - t;
    if frac >= 0.5 {
        t + 1.0
    } else if frac <= -0.5 {
        t - 1.0
    } else {
        t
    }
}
pub(crate) fn pow10(exp: f64) -> f64 {
    // exponent comes from a CSS number token; clamp to f64 range.
    let mut e = exp as i32;
    if exp > 308.0 {
        return f64::INFINITY;
    }
    if exp < -308.0 {
        return 0.0;
    }
    let mut result = 1.0f64;
    let mut base = 10.0f64;
    if e < 0 {
        base = 0.1;
        e = -e;
    }
    while e > 0 {
        if e & 1 == 1 {
            result *= base;
        }
        base *= base;
        e >>= 1;
    }
    result
}
