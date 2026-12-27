//! Pixel transfer from the engine's RGBA canvas to a presentation buffer.
//!
//! The rasteriser keeps its framebuffer as straight-alpha RGBA bytes
//! (`cantle_ui_render::Canvas`), while `softbuffer` presents 32-bit words laid
//! out as `0x00RRGGBB` (the high byte is unused). [`blit_rects`] converts only
//! the damaged rectangles of the last frame, so an interaction that touches a
//! 64×64 tile copies 4 096 pixels instead of a full 1200×800 frame.

/// Pack one straight-alpha RGBA pixel into `0x00RRGGBB`.
///
/// Opaque pixels pass through unchanged. A translucent pixel (the root of a
/// screen normally covers the whole viewport, so this is a safety net) is
/// composited over black, because the presentation buffer carries no alpha.
#[inline]
pub fn pack(r: u8, g: u8, b: u8, a: u8) -> u32 {
    if a == 255 {
        ((r as u32) << 16) | ((g as u32) << 8) | b as u32
    } else if a == 0 {
        0
    } else {
        let f = a as u32;
        let pr = (r as u32 * f + 127) / 255;
        let pg = (g as u32 * f + 127) / 255;
        let pb = (b as u32 * f + 127) / 255;
        (pr << 16) | (pg << 8) | pb
    }
}

/// Copy `rects` (`[x0, y0, x1, y1]`, device pixels, `x1`/`y1` exclusive) from
/// an RGBA canvas into a `0x00RRGGBB` destination buffer.
///
/// Both the canvas and the destination are clipped: a rectangle that reaches
/// past either edge is truncated, and rectangles entirely outside are
/// skipped. Pixels outside `rects` are never written, which is what keeps
/// the per-frame cost proportional to the damage. Returns the number of
/// destination pixels written.
pub fn blit_rects(
    canvas: &[u8],
    canvas_w: usize,
    canvas_h: usize,
    rects: &[[i32; 4]],
    dst: &mut [u32],
    dst_w: usize,
    dst_h: usize,
) -> usize {
    if canvas_w == 0 || canvas_h == 0 || dst_w == 0 || dst_h == 0 {
        return 0;
    }
    if canvas.len() < canvas_w * canvas_h * 4 || dst.len() < dst_w * dst_h {
        return 0;
    }
    let mut copied = 0usize;
    for r in rects {
        let x0 = r[0].max(0);
        let y0 = r[1].max(0);
        let x1 = r[2].min(canvas_w as i32).min(dst_w as i32);
        let y1 = r[3].min(canvas_h as i32).min(dst_h as i32);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        for y in y0..y1 {
            let src_row = (y as usize) * canvas_w * 4;
            let dst_row = (y as usize) * dst_w;
            for x in x0..x1 {
                let s = src_row + (x as usize) * 4;
                dst[dst_row + x as usize] = pack(canvas[s], canvas[s + 1], canvas[s + 2], canvas[s + 3]);
            }
            copied += (x1 - x0) as usize;
        }
    }
    copied
}

/// Copy the whole canvas (used after a full rasterise, a resize or a scale
/// factor change).
pub fn blit_all(canvas: &[u8], canvas_w: usize, canvas_h: usize, dst: &mut [u32], dst_w: usize, dst_h: usize) -> usize {
    if canvas_w == 0 || canvas_h == 0 {
        return 0;
    }
    let full = [[0, 0, canvas_w as i32, canvas_h as i32]];
    blit_rects(canvas, canvas_w, canvas_h, &full, dst, dst_w, dst_h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(w: usize, h: usize) -> Vec<u8> {
        let mut v = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                v.extend_from_slice(&[(x * 10) as u8, (y * 10) as u8, 0x40, 255]);
            }
        }
        v
    }

    #[test]
    fn packs_rgb_and_ignores_opaque_alpha() {
        assert_eq!(pack(0x12, 0x34, 0x56, 255), 0x0012_3456);
        assert_eq!(pack(0xff, 0xff, 0xff, 255), 0x00ff_ffff);
        assert_eq!(pack(0, 0, 0, 255), 0);
    }

    #[test]
    fn translucent_pixels_composite_over_black() {
        assert_eq!(pack(200, 100, 50, 0), 0);
        // 50% alpha: 200*128/255 ≈ 100, 100*128/255 ≈ 50, 50*128/255 ≈ 25.
        assert_eq!(pack(200, 100, 50, 128), (100 << 16) | (50 << 8) | 25);
        assert_eq!(pack(255, 255, 255, 255), 0x00ff_ffff);
    }

    #[test]
    fn blit_all_matches_the_canvas_pixel_for_pixel() {
        let (w, h) = (4, 3);
        let src = canvas(w, h);
        let mut dst = vec![0u32; w * h];
        assert_eq!(blit_all(&src, w, h, &mut dst, w, h), w * h);
        for y in 0..h {
            for x in 0..w {
                assert_eq!(dst[y * w + x], pack(src[(y * w + x) * 4], src[(y * w + x) * 4 + 1], src[(y * w + x) * 4 + 2], 255));
                assert_eq!(dst[y * w + x], ((x * 10) as u32) << 16 | ((y * 10) as u32) << 8 | 0x40);
            }
        }
    }

    #[test]
    fn blit_rects_only_touches_the_damaged_rectangle() {
        let (w, h) = (6, 5);
        let src = canvas(w, h);
        let mut dst = vec![0xdead_beefu32; w * h];
        let copied = blit_rects(&src, w, h, &[[2, 1, 4, 3]], &mut dst, w, h);
        assert_eq!(copied, 4);
        for y in 0..h {
            for x in 0..w {
                let inside = (2..4).contains(&x) && (1..3).contains(&y);
                let px = dst[y * w + x];
                if inside {
                    assert_eq!(px, ((x * 10) as u32) << 16 | ((y * 10) as u32) << 8 | 0x40, "inside {x},{y}");
                } else {
                    assert_eq!(px, 0xdead_beef, "outside {x},{y} must keep its old value");
                }
            }
        }
    }

    #[test]
    fn a_small_interaction_copies_few_pixels() {
        let (w, h) = (1200, 800);
        let src = vec![255u8; w * h * 4];
        let mut dst = vec![0u32; w * h];
        // One 64 px tile.
        assert_eq!(blit_rects(&src, w, h, &[[64, 64, 128, 128]], &mut dst, w, h), 64 * 64);
        // Full frame for comparison.
        assert_eq!(blit_all(&src, w, h, &mut dst, w, h), w * h);
    }

    #[test]
    fn rectangles_are_clipped_to_canvas_and_destination() {
        let (w, h) = (4, 4);
        let src = canvas(w, h);
        let mut dst = vec![0u32; 2 * 2];
        // Rect larger than both surfaces: clipped to 2×2 of the destination.
        assert_eq!(blit_rects(&src, w, h, &[[0, 0, 99, 99]], &mut dst, 2, 2), 4);
        assert_eq!(dst[0], 0x0000_0040);
        assert_eq!(dst[3], ((1 * 10) as u32) << 16 | ((1 * 10) as u32) << 8 | 0x40);
    }

    #[test]
    fn rectangles_outside_are_skipped_and_empty_inputs_are_safe() {
        let (w, h) = (3, 3);
        let src = canvas(w, h);
        let mut dst = vec![7u32; w * h];
        assert_eq!(blit_rects(&src, w, h, &[[10, 10, 20, 20], [2, 2, 2, 3], [-5, -5, -1, -1]], &mut dst, w, h), 0);
        assert!(dst.iter().all(|&p| p == 7));
        assert_eq!(blit_rects(&src, w, h, &[[0, 0, 3, 3]], &mut dst, 0, 0), 0);
        assert_eq!(blit_rects(&[], 0, 0, &[[0, 0, 1, 1]], &mut dst, w, h), 0);
        assert_eq!(blit_rects(&[1, 2, 3], w, h, &[[0, 0, 3, 3]], &mut dst, w, h), 0);
    }
}
