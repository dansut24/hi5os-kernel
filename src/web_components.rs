// Third-party browser components adopted with licence attribution
// (Daniel, 2026-12-30: component reuse OK with licence referenced).
// See THIRD_PARTY_NOTICES.md at the repository root and
// docs/HI5BROWSER-COMPONENTS.md for the staged adoption plan.
//
// Stage A (this module):
// - Taffy 0.17 (MIT, no_std + alloc) computes CSS grid track sizing for
//   the bounded 1..=4 track model in webpage::track_widths, replacing
//   the hand-rolled fr/fixed distribution with the same semantics.
// cssparser/selectors/html5ever are std-only upstream today and fail
// to link into the no_std kernel (duplicate panic_impl); they are
// gated on the alloc/std audit / vendoring decision recorded in
// docs/HI5BROWSER-COMPONENTS.md.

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
    let ok = tracks_ok && flex_ok;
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
