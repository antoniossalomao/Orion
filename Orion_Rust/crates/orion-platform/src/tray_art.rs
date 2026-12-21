//! Desenho do ícone da bandeja, sem depender do Windows (testável em qualquer sistema).
//! F18.06: com a webcam ligada, o ícone ganha a luz da câmera, um ponto vermelho no canto superior direito
//! (REGRAS.md: a câmera só liga por pedido seu, e cada uso fica registrado).

/// Lado do ícone, em pixels.
pub const SIZE: usize = 32;

const STAR: [u8; 4] = [170, 195, 255, 255];
const DOT: [u8; 4] = [255, 77, 94, 255];
const RING: [u8; 4] = [11, 12, 15, 255];
/// Centro e raio da luz da câmera, longe das três estrelas.
const DOT_CENTER: (i32, i32) = (25, 7);
const DOT_RADIUS: i32 = 5;

/// Estado da câmera que a bandeja mostra.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CameraLight {
    /// A webcam está ligada agora.
    pub on: bool,
    /// A chave geral deixa a câmera ligar.
    pub allowed: bool,
}

/// Ícone RGBA 32×32: as três estrelas do Orion e, com `camera_on`, a luz da câmera.
pub fn tray_rgba(camera_on: bool) -> Vec<u8> {
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    let mut put = |x: i32, y: i32, c: [u8; 4]| {
        if (0..SIZE as i32).contains(&x) && (0..SIZE as i32).contains(&y) {
            let i = (y as usize * SIZE + x as usize) * 4;
            rgba[i..i + 4].copy_from_slice(&c);
        }
    };
    for (x, y) in [(8, 9), (16, 16), (24, 23)] {
        for dx in -2i32..=2 {
            for dy in -2i32..=2 {
                if dx.abs() + dy.abs() <= 2 {
                    put(x + dx, y + dy, STAR);
                }
            }
        }
    }
    if camera_on {
        let (cx, cy) = DOT_CENTER;
        let outer = DOT_RADIUS + 1;
        for dy in -outer..=outer {
            for dx in -outer..=outer {
                let d2 = dx * dx + dy * dy;
                if d2 <= DOT_RADIUS * DOT_RADIUS {
                    put(cx + dx, cy + dy, DOT);
                } else if d2 <= outer * outer {
                    // contorno escuro para o ponto aparecer em barra de tarefas clara também
                    put(cx + dx, cy + dy, RING);
                }
            }
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(rgba: &[u8], x: usize, y: usize) -> [u8; 4] {
        let i = (y * SIZE + x) * 4;
        rgba[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn luz_so_aparece_com_a_camera_ligada() {
        let apagada = tray_rgba(false);
        let acesa = tray_rgba(true);
        assert_eq!(apagada.len(), SIZE * SIZE * 4);
        assert_eq!(pixel(&apagada, 25, 7), [0, 0, 0, 0]);
        assert_eq!(pixel(&acesa, 25, 7), DOT);
        // as estrelas continuam no mesmo lugar, com ou sem a luz
        for (x, y) in [(8, 9), (16, 16), (24, 23)] {
            assert_eq!(pixel(&apagada, x, y), STAR);
            assert_eq!(pixel(&acesa, x, y), STAR);
        }
        // fora da luz, os dois ícones são iguais
        let diferentes = (0..SIZE * SIZE).filter(|i| apagada[i * 4..i * 4 + 4] != acesa[i * 4..i * 4 + 4]).count();
        assert!(diferentes > 0 && diferentes < 160, "{diferentes} pixels mudaram");
    }
}
