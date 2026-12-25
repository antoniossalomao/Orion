//! Ícone do Orion desenhado em código: as três estrelas do Cinturão, com halo suave e linha discreta.
//!
//! Usado pela janela, pela bandeja e pelo instalador sem arquivo de imagem embutido. A constelação animada das
//! telas é o `sky.js` do `orion-ui`.

use std::sync::OnceLock;

const SPRITE_SIZE: usize = 128;

/// Tabela 128×128 pré-computada do gradiente radial dos sprites em ponto fixo `0..=256`.
static SPRITE_ALPHA_LUT: OnceLock<Box<[u16; SPRITE_SIZE * SPRITE_SIZE]>> = OnceLock::new();

fn sprite_lut() -> &'static [u16; SPRITE_SIZE * SPRITE_SIZE] {
    SPRITE_ALPHA_LUT.get_or_init(|| {
        let mut table = Box::new([0u16; SPRITE_SIZE * SPRITE_SIZE]);
        let half = (SPRITE_SIZE as f32) * 0.5;
        for y in 0..SPRITE_SIZE {
            for x in 0..SPRITE_SIZE {
                let dx = (x as f32 + 0.5) - half;
                let dy = (y as f32 + 0.5) - half;
                let norm = (dx * dx + dy * dy).sqrt() / half;
                table[y * SPRITE_SIZE + x] = (sprite_radial_alpha(norm) * 256.0).round() as u16;
            }
        }
        table
    })
}

/// Avalia a curva radial de alpha dos sprites 128×128 do protótipo:
/// `0.00 -> 1.00`, `0.08 -> 0.75`, `0.25 -> 0.22`, `0.55 -> 0.05`, `1.00 -> 0.00`.
#[inline]
fn sprite_radial_alpha(norm_dist: f32) -> f32 {
    let d = norm_dist.clamp(0.0, 1.0);
    if d <= 0.08 {
        1.0 + (0.75 - 1.0) * (d / 0.08)
    } else if d <= 0.25 {
        0.75 + (0.22 - 0.75) * ((d - 0.08) / (0.25 - 0.08))
    } else if d <= 0.55 {
        0.22 + (0.05 - 0.22) * ((d - 0.25) / (0.55 - 0.25))
    } else if d < 1.0 {
        0.05 * (1.0 - (d - 0.55) / (1.0 - 0.55))
    } else {
        0.0
    }
}

/// Blit aditivo (`globalCompositeOperation = "lighter"`) usando a LUT radial 128×128 em ponto fixo (zero float no loop interno).
#[inline]
fn blit_sprite_buf(
    buf: &mut [u8],
    width: u32,
    height: u32,
    cx: f32,
    cy: f32,
    size: f32,
    rgb: (u8, u8, u8),
    alpha: f32,
) {
    if size <= 0.5 || alpha <= 0.002 {
        return;
    }
    let lut = sprite_lut();
    let half = size * 0.5;
    let inv_size = (SPRITE_SIZE as f32) / size;
    let w = width as i32;
    let h = height as i32;
    let x0 = ((cx - half).floor() as i32).max(0);
    let x1 = ((cx + half).ceil() as i32).min(w - 1);
    let y0 = ((cy - half).floor() as i32).max(0);
    let y1 = ((cy + half).ceil() as i32).min(h - 1);

    let r_fixed = ((rgb.0 as f32) * alpha * 256.0).round() as u32;
    let g_fixed = ((rgb.1 as f32) * alpha * 256.0).round() as u32;
    let b_fixed = ((rgb.2 as f32) * alpha * 256.0).round() as u32;
    let left = cx - half;
    let top = cy - half;

    for py in y0..=y1 {
        let sy = (((py as f32 + 0.5) - top) * inv_size) as usize;
        if sy >= SPRITE_SIZE {
            continue;
        }
        let row_lut = &lut[sy * SPRITE_SIZE..(sy + 1) * SPRITE_SIZE];
        let row_offset = (py as usize) * (width as usize) * 4;
        for px in x0..=x1 {
            let sx = (((px as f32 + 0.5) - left) * inv_size) as usize;
            if sx >= SPRITE_SIZE {
                continue;
            }
            let w_a = row_lut[sx] as u32;
            if w_a > 0 {
                let idx = row_offset + (px as usize) * 4;
                buf[idx] = (buf[idx] as u32 + ((r_fixed * w_a) >> 16)).min(255) as u8;
                buf[idx + 1] = (buf[idx + 1] as u32 + ((g_fixed * w_a) >> 16)).min(255) as u8;
                buf[idx + 2] = (buf[idx + 2] as u32 + ((b_fixed * w_a) >> 16)).min(255) as u8;
            }
        }
    }
}

#[inline]
fn draw_disc_buf(
    buf: &mut [u8],
    width: u32,
    height: u32,
    cx: f32,
    cy: f32,
    radius: f32,
    rgb: (u8, u8, u8),
    alpha: f32,
    additive: bool,
) {
    if alpha <= 0.002 {
        return;
    }
    let bound = radius + 1.0;
    let w = width as i32;
    let h = height as i32;
    let x0 = ((cx - bound).floor() as i32).max(0);
    let x1 = ((cx + bound).ceil() as i32).min(w - 1);
    let y0 = ((cy - bound).floor() as i32).max(0);
    let y1 = ((cy + bound).ceil() as i32).min(h - 1);

    for py in y0..=y1 {
        for px in x0..=x1 {
            let dx = (px as f32 + 0.5) - cx;
            let dy = (py as f32 + 0.5) - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let cov = (radius + 0.5 - dist).clamp(0.0, 1.0);
            let a = (cov * alpha).clamp(0.0, 1.0);
            if a > 0.002 {
                blend_buf_pixel(buf, width, px as u32, py as u32, rgb, a, additive);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_aa_line_buf(
    buf: &mut [u8],
    width: u32,
    height: u32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    stroke_w: f32,
    rgb0: (u8, u8, u8),
    rgb1: (u8, u8, u8),
    a0: f32,
    a1: f32,
    additive: bool,
) {
    let dx = bx - ax;
    let dy = by - ay;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 0.25 {
        return;
    }
    let inv_len_sq = 1.0 / len_sq;
    let half_w = stroke_w * 0.5;
    let pad = half_w + 1.2;
    let max_dist_sq = (half_w + 1.0) * (half_w + 1.0);
    let w = width as i32;
    let h = height as i32;
    let bx_min = ((ax.min(bx) - pad).floor() as i32).max(0);
    let bx_max = ((ax.max(bx) + pad).ceil() as i32).min(w - 1);
    let y0 = ((ay.min(by) - pad).floor() as i32).max(0);
    let y1 = ((ay.max(by) + pad).ceil() as i32).min(h - 1);

    // Recorte horizontal por scanline quando a linha tem componente vertical relevante
    let has_steep_y = dy.abs() > 2.0;
    let slope_x_over_y = if has_steep_y { dx / dy } else { 0.0 };
    let scan_pad = if has_steep_y {
        pad * (1.0 + slope_x_over_y.abs()) + 1.5
    } else {
        0.0
    };

    for py in y0..=y1 {
        let pyf = py as f32 + 0.5;
        let (x0, x1) = if has_steep_y {
            let cx_at_y = ax + (pyf - ay) * slope_x_over_y;
            (
                ((cx_at_y - scan_pad).floor() as i32).max(bx_min),
                ((cx_at_y + scan_pad).ceil() as i32).min(bx_max),
            )
        } else {
            (bx_min, bx_max)
        };
        for px in x0..=x1 {
            let pxf = px as f32 + 0.5;
            let t = (((pxf - ax) * dx + (pyf - ay) * dy) * inv_len_sq).clamp(0.0, 1.0);
            let proj_x = ax + dx * t;
            let proj_y = ay + dy * t;
            let dist_sq = (pxf - proj_x).powi(2) + (pyf - proj_y).powi(2);
            if dist_sq <= max_dist_sq {
                let dist = dist_sq.sqrt();
                let cov = (half_w + 0.5 - dist).clamp(0.0, 1.0);
                let a = (a0 + (a1 - a0) * t) * cov;
                if a > 0.002 {
                    let r = (rgb0.0 as f32 + (rgb1.0 as f32 - rgb0.0 as f32) * t) as u8;
                    let g = (rgb0.1 as f32 + (rgb1.1 as f32 - rgb0.1 as f32) * t) as u8;
                    let b = (rgb0.2 as f32 + (rgb1.2 as f32 - rgb0.2 as f32) * t) as u8;
                    blend_buf_pixel(buf, width, px as u32, py as u32, (r, g, b), a, additive);
                }
            }
        }
    }
}

#[inline]
fn blend_buf_pixel(
    buf: &mut [u8],
    width: u32,
    x: u32,
    y: u32,
    rgb: (u8, u8, u8),
    alpha: f32,
    additive: bool,
) {
    let idx = ((y * width + x) * 4) as usize;
    if additive {
        buf[idx] = (buf[idx] as f32 + rgb.0 as f32 * alpha).min(255.0) as u8;
        buf[idx + 1] = (buf[idx + 1] as f32 + rgb.1 as f32 * alpha).min(255.0) as u8;
        buf[idx + 2] = (buf[idx + 2] as f32 + rgb.2 as f32 * alpha).min(255.0) as u8;
    } else {
        let inv = 1.0 - alpha;
        buf[idx] = (buf[idx] as f32 * inv + rgb.0 as f32 * alpha) as u8;
        buf[idx + 1] = (buf[idx + 1] as f32 * inv + rgb.1 as f32 * alpha) as u8;
        buf[idx + 2] = (buf[idx + 2] as f32 * inv + rgb.2 as f32 * alpha) as u8;
    }
}

/// Gera o ícone oficial do Orion (as 3 estrelas do Cinturão com linha sutil e blur radial suave
/// sobre fundo `#05080f` com cantos arredondados), baseado em `orion.svg`.
pub fn generate_belt_icon_rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let scale = s / 64.0;
    let mut buf = vec![0u8; (size * size * 4) as usize];

    // 1. Fundo arredondado (#05080f, rx = 14 na escala 64x64)
    let rx = 14.0 * scale;
    for py in 0..size {
        for px in 0..size {
            let x = px as f32 + 0.5;
            let y = py as f32 + 0.5;
            let dx = if x < rx {
                rx - x
            } else if x > s - rx {
                x - (s - rx)
            } else {
                0.0
            };
            let dy = if y < rx {
                rx - y
            } else if y > s - rx {
                y - (s - rx)
            } else {
                0.0
            };
            let dist = (dx * dx + dy * dy).sqrt();
            let cov = (rx + 0.5 - dist).clamp(0.0, 1.0);
            if cov > 0.0 {
                let idx = ((py * size + px) * 4) as usize;
                buf[idx] = 5;
                buf[idx + 1] = 8;
                buf[idx + 2] = 15;
                buf[idx + 3] = (cov * 255.0).round() as u8;
            }
        }
    }

    // Coordenadas das 3 estrelas na grade 64x64: (16, 40), (31, 31), (47, 22)
    let p1 = (16.0 * scale, 40.0 * scale);
    let p2 = (31.0 * scale, 31.0 * scale);
    let p3 = (47.0 * scale, 22.0 * scale);

    // 2. Halo central nebuloso suave (#8fabff)
    blit_sprite_buf(
        &mut buf,
        size,
        size,
        p2.0,
        p2.1,
        36.0 * scale,
        (143, 171, 255),
        0.35,
    );

    // 3. Linha conectando as 3 estrelas (#8fabff)
    draw_aa_line_buf(
        &mut buf,
        size,
        size,
        p1.0,
        p1.1,
        p3.0,
        p3.1,
        1.8 * scale,
        (143, 171, 255),
        (143, 171, 255),
        0.55,
        0.55,
        true,
    );

    // 4. Blur radial (halo) + núcleo das 3 estrelas (#eef2ff)
    for &(cx, cy, r_core, r_halo) in &[
        (p1.0, p1.1, 3.6 * scale, 22.0 * scale),
        (p2.0, p2.1, 4.2 * scale, 26.0 * scale),
        (p3.0, p3.1, 3.6 * scale, 22.0 * scale),
    ] {
        blit_sprite_buf(
            &mut buf,
            size,
            size,
            cx,
            cy,
            r_halo,
            (164, 185, 255),
            0.75,
        );
        blit_sprite_buf(
            &mut buf,
            size,
            size,
            cx,
            cy,
            r_halo * 0.45,
            (238, 242, 255),
            0.85,
        );
        draw_disc_buf(
            &mut buf,
            size,
            size,
            cx,
            cy,
            r_core,
            (238, 242, 255),
            1.0,
            false,
        );
    }

    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icone_tem_cantos_transparentes_e_estrela_central_clara() {
        let v = generate_belt_icon_rgba(64);
        assert_eq!(v.len(), 64 * 64 * 4);
        assert_eq!(v[3], 0, "canto arredondado");
        let centro = (31 * 64 + 31) * 4;
        assert!(v[centro] > 200 && v[centro + 2] > 240 && v[centro + 3] == 255);
    }
}
