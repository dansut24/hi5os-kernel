// Third-party browser components adopted with licence attribution
// (Daniel, 2026-12-30: component reuse OK with licence referenced).
// See THIRD_PARTY_NOTICES.md at the repository root and
// docs/HI5BROWSER-COMPONENTS.md for the staged adoption plan.
//
// Stage A (this module):
// - Taffy 0.17 (MIT, no_std + alloc) computes CSS grid track sizing for
//   the bounded 1..=4 track model in webpage::track_widths, replacing
//   the hand-rolled fr/fixed distribution with the same semantics.
// Stage B: vendored cssparser 0.38.0 (MPL-2.0, vendor/cssparser,
// no_std+alloc fork; Daniel approved vendoring 2026-12-30) parses
// declaration lists for webpage::style. selectors/html5ever remain
// gated on their audits (docs/HI5BROWSER-COMPONENTS.md).

use alloc::vec;
use alloc::string::String;
use alloc::vec::Vec;

/// Grid track sizing via Taffy. `tracks` uses webpage's encoding:
/// FIXED_TRACK (0x8000) | px, AUTO_TRACK (0x4000), otherwise fr weight.
/// Returns pixel widths, or None when fixed tracks overflow, a track
/// would be narrower than 24px, or Taffy rejects the layout; callers
/// keep their existing fallback for None.
pub fn grid_track_widths(
    width: usize,
    gap: usize,
    count: usize,
    tracks: [u16; 4],
) -> Option<[usize; 4]> {
    const FIXED_TRACK: u16 = 0x8000;
    const AUTO_TRACK: u16 = 0x4000;
    if !(1..=4).contains(&count) || width == 0 {
        return None;
    }
    let usable = width.checked_sub(gap.checked_mul(count - 1)?)?;
    let mut fixed = 0usize;
    for &t in &tracks[..count] {
        if t & FIXED_TRACK != 0 {
            fixed += usize::from(t & !FIXED_TRACK);
        }
    }
    if fixed > usable {
        return None;
    }
    use taffy::prelude::*;
    let columns: Vec<GridTemplateComponent<String>> = tracks[..count]
        .iter()
        .map(|&t| {
            GridTemplateComponent::Single(if t & FIXED_TRACK != 0 {
                length(f32::from(t & !FIXED_TRACK))
            } else if t == AUTO_TRACK {
                fr(1.0)
            } else {
                fr(f32::from(t.max(1)))
            })
        })
        .collect();
    let mut tree: TaffyTree<()> = TaffyTree::new();
    let mut children = Vec::new();
    for _ in 0..count {
        children.push(tree.new_leaf(Style::default()).ok()?);
    }
    let root = tree
        .new_with_children(
            Style {
                display: Display::Grid,
                grid_template_columns: columns,
                gap: Size {
                    width: length(gap as f32),
                    height: length(0.0),
                },
                size: Size {
                    width: length(width as f32),
                    height: auto(),
                },
                ..Default::default()
            },
            &children,
        )
        .ok()?;
    tree.compute_layout(root, Size::MAX_CONTENT).ok()?;
    let mut result = [0usize; 4];
    let mut assigned = 0usize;
    for (i, child) in children.iter().enumerate() {
        let w = tree.layout(*child).ok()?.size.width;
        if !(w >= 23.5) {
            return None;
        }
        // Round cumulatively so widths + gaps sum to the container.
        let edge = if i + 1 == count {
            width
        } else {
            assigned + w as usize + gap
        };
        result[i] = if i + 1 == count {
            width - assigned
        } else {
            w as usize
        };
        assigned = edge;
    }
    Some(result)
}


/// Whether fixed-width flex items plus gaps fit a row, via Taffy
/// flexbox. Stage C will route nav/card row packing through this.
/// First-row flex layout via Taffy flexbox with wrapping (Stage C):
/// items are (basis_px, flex_grow); returns (x, width) for the items
/// Taffy places on the first row, in order. Card lists (CBC
/// contentListCards flex-wrap with flex:270px / flex:25% cards, BBC
/// card rows) form through this instead of intrinsic-text widths,
/// which measured a card by its longest headline and stacked them.
pub fn flex_first_row(width: usize, gap: usize, items: &[(usize, u8)]) -> Option<Vec<(usize, usize)>> {
    use taffy::prelude::*;
    if width == 0 || items.is_empty() {
        return None;
    }
    let mut tree: TaffyTree<()> = TaffyTree::new();
    let mut children = Vec::new();
    for &(basis, grow) in items {
        children.push(tree.new_leaf(Style {
            size: Size { width: length(basis.max(1) as f32), height: length(20.0) },
            flex_grow: f32::from(grow),
            flex_shrink: 1.0,
            flex_basis: length(basis.max(1) as f32),
            ..Default::default()
        }).ok()?);
    }
    let root = tree.new_with_children(Style {
        display: Display::Flex,
        flex_wrap: FlexWrap::Wrap,
        gap: Size { width: length(gap as f32), height: length(0.0) },
        size: Size { width: length(width as f32), height: auto() },
        ..Default::default()
    }, &children).ok()?;
    tree.compute_layout(root, Size::MAX_CONTENT).ok()?;
    let mut out = Vec::new();
    for child in &children {
        let l = tree.layout(*child).ok()?;
        if l.location.y > 0.5 {
            break;
        }
        out.push((l.location.x as usize, l.size.width as usize));
    }
    if out.is_empty() { None } else { Some(out) }
}

pub fn flex_row_fits(width: usize, gap: usize, items: &[usize]) -> bool {
    use taffy::prelude::*;
    let mut tree: TaffyTree<()> = TaffyTree::new();
    let mut children = Vec::new();
    for &w in items {
        let Ok(child) = tree.new_leaf(Style {
            size: Size { width: length(w as f32), height: length(20.0) },
            flex_shrink: 0.0,
            ..Default::default()
        }) else { return false };
        children.push(child);
    }
    let Ok(root) = tree.new_with_children(
        Style {
            display: Display::Flex,
            gap: Size { width: length(gap as f32), height: length(0.0) },
            size: Size { width: length(width as f32), height: auto() },
            ..Default::default()
        },
        &children,
    ) else { return false };
    if tree.compute_layout(root, Size::MAX_CONTENT).is_err() {
        return false;
    }
    children.iter().all(|c| {
        tree.layout(*c)
            .is_ok_and(|l| l.location.x + l.size.width <= width as f32 + 0.5)
    })
}

/// Declaration list parsing via vendored cssparser (Stage B).
/// Returns (name, value) byte pairs in source order, value excluding
/// the trailing `!important` (reported separately), or None when the
/// body is not valid UTF-8 (caller falls back to the legacy splitter).
/// Spec tokenisation means semicolons/colons inside strings, url()
/// and nested functions no longer split declarations incorrectly,
/// and malformed declarations are dropped per CSS Syntax error
/// recovery instead of poisoning neighbours. Bounded: at most 512
/// declarations, names <= 128 bytes, values <= 8192 bytes.
pub fn css_declarations(body: &[u8]) -> Option<Vec<(Vec<u8>, Vec<u8>, bool)>> {
    let text = core::str::from_utf8(body).ok()?;
    struct DeclParser;
    impl<'i> cssparser::DeclarationParser<'i> for DeclParser {
        type Declaration = (Vec<u8>, Vec<u8>, bool);
        type Error = ();
        fn parse_value(
            &mut self,
            name: cssparser::CowRcStr<'i>,
            input: &mut cssparser::Parser<'i>,
            _start: &cssparser::ParserState,
        ) -> Result<Self::Declaration, cssparser::ParseError<Self::Error>> {
            let value_start = input.position();
            let mut value_end = value_start;
            let mut important = false;
            // Consume the whole value (descending into nested
            // function/block tokens), tracking top-level token start
            // states so a trailing `! important` can be excluded.
            fn consume(
                input: &mut cssparser::Parser,
                tail: &mut [Option<cssparser::ParserState>; 2],
                ntokens: &mut usize,
                value_end: &mut cssparser::SourcePosition,
                depth: usize,
            ) {
                loop {
                    let before = input.state();
                    match input.next_including_whitespace() {
                        Ok(token) => {
                            let nested = matches!(
                                token,
                                cssparser::Token::Function(_)
                                    | cssparser::Token::ParenthesisBlock
                                    | cssparser::Token::SquareBracketBlock
                                    | cssparser::Token::CurlyBracketBlock
                            );
                            if !matches!(token, cssparser::Token::WhiteSpace(_)) {
                                if depth == 0 {
                                    tail[*ntokens % 2] = Some(before);
                                    *ntokens += 1;
                                }
                                *value_end = input.position();
                            }
                            if nested && depth < 16 {
                                let _ = input.parse_nested_block(|inner| {
                                    consume(inner, tail, ntokens, value_end, depth + 1);
                                    Ok::<(), cssparser::ParseError<()>>(())
                                });
                                *value_end = input.position();
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
            let mut tail: [Option<cssparser::ParserState>; 2] = [None, None];
            let mut ntokens = 0usize;
            consume(input, &mut tail, &mut ntokens, &mut value_end, 0);
            if ntokens >= 2 {
                if let Some(bang) = &tail[(ntokens - 2) % 2] {
                    let slice = input.slice_from(bang.position());
                    let mut it = slice.splitn(2, '!');
                    if it.next().is_some_and(|h| h.trim().is_empty())
                        && it.next().is_some_and(|t| t.trim().eq_ignore_ascii_case("important"))
                    {
                        important = true;
                        value_end = bang.position();
                    }
                }
            }
            let value = input.slice(value_start..value_end).trim();
            if name.len() > 128 || value.len() > 8192 {
                return Err(cssparser::ParseError::unexpected_token());
            }
            Ok((name.as_bytes().to_vec(), value.as_bytes().to_vec(), important))
        }
    }
    impl<'i> cssparser::AtRuleParser<'i> for DeclParser {
        type Prelude = ();
        type AtRule = (Vec<u8>, Vec<u8>, bool);
        type Error = ();
    }
    impl<'i> cssparser::QualifiedRuleParser<'i> for DeclParser {
        type Prelude = ();
        type QualifiedRule = (Vec<u8>, Vec<u8>, bool);
        type Error = ();
    }
    impl<'i> cssparser::RuleBodyItemParser<'i, (Vec<u8>, Vec<u8>, bool), ()> for DeclParser {
        fn parse_declarations(&self) -> bool {
            true
        }
        fn parse_qualified(&self) -> bool {
            false
        }
    }
    let mut parser = cssparser::Parser::new(text);
    parser.set_nested_block_limit(32);
    let mut decl_parser = DeclParser;
    let mut out = Vec::new();
    for item in cssparser::RuleBodyParser::new(&mut parser, &mut decl_parser) {
        if let Ok(decl) = item {
            if out.len() >= 512 {
                break;
            }
            out.push(decl);
        }
    }
    Some(out)
}

pub fn self_test() -> bool {
    // BBC-like card grid: 4 equal tracks, hero spans two (2x width).
    let equal = grid_track_widths(1219, 16, 4, [1, 1, 1, 1]);
    let mixed = grid_track_widths(500, 10, 3, [0x8000 | 120, 1, 2, 0]);
    let overflow = grid_track_widths(200, 10, 2, [0x8000 | 180, 1, 0, 0]);
    let narrow = grid_track_widths(50, 10, 2, [1, 1, 0, 0]);
    let tracks_ok = equal.is_some_and(|w| w.iter().sum::<usize>() + 48 == 1219 && w[0] > 280)
        && mixed == Some([120, 120, 240, 0])
        && overflow.is_none()
        && narrow.is_none();
    // Flex row (nav packing shape): fixed items + gap fit check via
    // Taffy flexbox, the Stage C replacement path for row packing.
    let flex_ok = flex_row_fits(800, 8, &[120, 90, 90, 110, 100])
        && !flex_row_fits(400, 8, &[120, 90, 90, 110, 100]);
    // CBC card list: 270px-basis cards wrap 4-across at 1219, and
    // 25%-basis cards (304px) also form a multi-card first row.
    let wrap_ok = flex_first_row(1219, 16, &[(270, 1); 8])
        .is_some_and(|r| r.len() == 4 && r[1].0 > r[0].0 + 200)
        && flex_first_row(1219, 16, &[(304, 1); 6])
            .is_some_and(|r| r.len() >= 3)
        && flex_first_row(1219, 16, &[(1219, 1), (270, 1)])
            .is_some_and(|r| r.len() == 1);
    // Stage B cssparser: strings/url()/nested functions must not
    // split declarations; !important and error recovery per spec.
    let decls = css_declarations(
        b"display:grid;content:'a;b:c';background:url(data:image/png;base64,AAA;BBB);          grid-template-columns:repeat(12,1fr);color:red!important;broken;order:2",
    );
    let css_ok = decls.as_ref().is_some_and(|d| {
        d.len() == 6
            && d[0].0 == b"display" && d[0].1 == b"grid" && !d[0].2
            && d[1].1 == b"'a;b:c'"
            && d[2].1.starts_with(b"url(data:image/png;base64,AAA;BBB)")
            && d[3].1 == b"repeat(12,1fr)"
            && d[4].0 == b"color" && d[4].1 == b"red" && d[4].2
            && d[5].0 == b"order" && d[5].1 == b"2"
    }) && css_declarations(b"color:\xff").is_none();
    let ok = tracks_ok && flex_ok && wrap_ok && css_ok;
    crate::serial::line(if ok {
        "H5K: WEB_COMPONENTS_OK"
    } else {
        "H5K: WEB_COMPONENTS_FAILED"
    });
    ok
}

// Keep `vec` import used on all feature combinations.
#[allow(dead_code)]
fn _vec_marker() -> Vec<u8> {
    vec![]
}
