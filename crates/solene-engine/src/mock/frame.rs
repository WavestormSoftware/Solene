//! The picture of a fake page.

use super::*;

pub(super) fn frame_dimensions(viewport: ViewportSize) -> (u32, u32) {
    let width = if viewport.width == 0 {
        DEFAULT_FRAME_WIDTH
    } else {
        viewport.width.clamp(1, MAX_FRAME_WIDTH)
    };
    let height = if viewport.height == 0 {
        DEFAULT_FRAME_HEIGHT
    } else {
        viewport.height.clamp(1, MAX_FRAME_HEIGHT)
    };
    (width, height)
}

pub(super) fn fill_rect(
    pixels: &mut [u8],
    stride: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    bgr: [u8; 3],
) {
    let row_stride = stride as usize;
    if row_stride == 0 {
        return;
    }
    let image_width = (row_stride / 4) as u32;
    let image_height = (pixels.len() / row_stride) as u32;
    let x_end = x.saturating_add(width).min(image_width);
    let y_end = y.saturating_add(height).min(image_height);
    for py in y..y_end {
        let row = py as usize * row_stride;
        for px in x..x_end {
            let index = row + px as usize * 4;
            pixels[index] = bgr[0];
            pixels[index + 1] = bgr[1];
            pixels[index + 2] = bgr[2];
            pixels[index + 3] = 255;
        }
    }
}

pub(super) fn make_cpu_frame(
    view_id: ViewId,
    frame_id: FrameId,
    viewport: ViewportSize,
) -> CpuFrame {
    let (width, height) = frame_dimensions(viewport);
    let stride = width * 4;
    let mut pixels = vec![0u8; (stride * height) as usize];
    fill_rect(&mut pixels, stride, 0, 0, width, height, [240, 242, 244]);

    const ACCENTS: [[u8; 3]; 3] = [
        [96, 128, 240],  // warm orange
        [180, 120, 230], // pink
        [150, 190, 110], // green
    ];
    let seed = view_id.get().wrapping_add(frame_id.get());
    let accent = ACCENTS[(seed % ACCENTS.len() as u64) as usize];

    let header_height = (height / 8).max(12).min(height);
    fill_rect(&mut pixels, stride, 0, 0, width, header_height, accent);

    let margin = (width / 16).max(4);
    let card_x = margin;
    let card_y = header_height.saturating_add(margin).min(height);
    let card_w = width.saturating_sub(margin.saturating_mul(2)).max(1);
    let card_h = height.saturating_sub(card_y.saturating_add(margin)).max(1);
    fill_rect(
        &mut pixels,
        stride,
        card_x,
        card_y,
        card_w,
        card_h,
        [252, 250, 248],
    );

    let line_height = (card_h / 24).clamp(2, 16);
    let line_width_max = card_w.saturating_mul(3) / 4;
    let line_gap = line_height.saturating_mul(2);
    let line_x = card_x.saturating_add(margin);
    let mut line_y = card_y.saturating_add(margin);
    let card_bottom = card_y.saturating_add(card_h);
    for line in 0..4u32 {
        let line_width = (line_width_max / 4)
            .saturating_mul(4 - line)
            .min(card_w.saturating_sub(margin.saturating_mul(2)));
        if line_width == 0 || line_y.saturating_add(line_height) > card_bottom {
            break;
        }
        fill_rect(
            &mut pixels,
            stride,
            line_x,
            line_y,
            line_width,
            line_height,
            [214, 214, 214],
        );
        line_y = line_y.saturating_add(line_gap);
    }

    let button_w = (card_w / 6).max(8).min(card_w);
    let button_h = (card_h / 8).max(6).min(card_h);
    let button_x = card_x.saturating_add(card_w.saturating_sub(button_w.saturating_add(margin)));
    let button_y = card_y.saturating_add(card_h.saturating_sub(button_h.saturating_add(margin)));
    fill_rect(
        &mut pixels,
        stride,
        button_x,
        button_y,
        button_w,
        button_h,
        accent,
    );

    CpuFrame {
        width,
        height,
        stride,
        format: PixelFormat::Bgra8888Premultiplied,
        pixels,
    }
}
