//! Correspondencia byte ↔ carácter del BPE byte-level (la de GPT-2): los bytes imprimibles se representan a sí mismos y el resto
//! se corre a U+0100 en adelante, así ningún token tiene espacios ni caracteres de control.

/// Carácter que representa a cada byte.
pub fn tabla() -> [char; 256] {
    let mut tabla = ['\0'; 256];
    let mut siguiente = 256u32;
    for (b, lugar) in tabla.iter_mut().enumerate() {
        let propio = matches!(b, 0x21..=0x7E | 0xA1..=0xAC | 0xAE..=0xFF);
        let codigo = if propio {
            b as u32
        } else {
            siguiente += 1;
            siguiente - 1
        };
        // Los códigos van de 0x21 a 0x143: todos son caracteres válidos.
        *lugar = char::from_u32(codigo).unwrap_or('\0');
    }
    tabla
}

/// Inversa de [`tabla`]: convierte un token del vocabulario a sus bytes.
pub struct Inversa {
    bytes: Vec<Option<u8>>,
}

impl Inversa {
    pub fn nueva(tabla: &[char; 256]) -> Self {
        let mut bytes = vec![None; 0x144];
        for (b, &c) in tabla.iter().enumerate() {
            bytes[c as usize] = Some(b as u8);
        }
        Self { bytes }
    }

    /// `None` si el token tiene un carácter que no representa a ningún byte.
    pub fn a_bytes(&self, token: &str) -> Option<Vec<u8>> {
        token
            .chars()
            .map(|c| self.bytes.get(c as usize).copied().flatten())
            .collect()
    }
}
