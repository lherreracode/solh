//! Imagen RGB de una captura de pantalla: recorte y codificación PNG. La usa `solh-wayland` (y la reexporta).
//! La codificación PNG necesita la característica `png` (sin ella `solh-comun` no depende de nada más que `libc`).

/// Imagen RGB de 8 bits por canal.
pub struct Imagen {
    pub ancho: u32,
    pub alto: u32,
    pub rgb: Vec<u8>,
}

impl Imagen {
    pub fn recortar(&self, x: u32, y: u32, ancho: u32, alto: u32) -> Imagen {
        let (x, y) = (x.min(self.ancho), y.min(self.alto));
        let (ancho, alto) = (ancho.min(self.ancho - x), alto.min(self.alto - y));
        let mut rgb = Vec::with_capacity((ancho * alto * 3) as usize);
        for fila in y..y + alto {
            let ini = ((fila * self.ancho + x) * 3) as usize;
            rgb.extend_from_slice(&self.rgb[ini..ini + (ancho * 3) as usize]);
        }
        Imagen { ancho, alto, rgb }
    }

    #[cfg(feature = "png")]
    pub fn a_png(&self) -> Result<Vec<u8>, String> {
        let mut salida = Vec::new();
        let mut cod = png::Encoder::new(&mut salida, self.ancho, self.alto);
        cod.set_color(png::ColorType::Rgb);
        cod.set_depth(png::BitDepth::Eight);
        cod.write_header()
            .map_err(|x| x.to_string())?
            .write_image_data(&self.rgb)
            .map_err(|x| x.to_string())?;
        Ok(salida)
    }
}

