use super::*;

// ------------------------------------------------------------------ Salida

pub struct Salida {
    pub de_nombre: String,
    pub de_email: String,
    pub para: Vec<String>,
    pub cc: Vec<String>,
    pub asunto: String,
    pub texto: String,
    pub html: Option<String>,
    pub adjuntos: Vec<(String, String, Vec<u8>)>, // nombre, tipo, datos
    pub en_respuesta_a: Option<String>,
    pub referencias: Option<String>,
}

/// Arma un mensaje MIME listo para SMTP. Los adjuntos van en base64 y el texto en quoted-printable.
pub fn construir(s: &Salida) -> Vec<u8> {
    let mut m = String::new();
    let ahora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let azar = {
        let mut b = [0u8; 8];
        let _ = getrandom::fill(&mut b);
        b.iter().map(|x| format!("{:02x}", x)).collect::<String>()
    };
    let dominio = s
        .de_email
        .split('@')
        .nth(1)
        .filter(|d| !d.is_empty())
        .unwrap_or("solh.local");
    let _ = write!(
        m,
        "From: {}\r\n",
        direccion_formateada(&s.de_nombre, &s.de_email)
    );
    if !s.para.is_empty() {
        let _ = write!(m, "To: {}\r\n", s.para.join(", "));
    }
    if !s.cc.is_empty() {
        let _ = write!(m, "Cc: {}\r\n", s.cc.join(", "));
    }
    let _ = write!(m, "Subject: {}\r\n", palabra_codificada(&s.asunto));
    let _ = write!(m, "Date: {}\r\n", fecha_rfc(ahora));
    let _ = write!(m, "Message-ID: <{}.{}@{}>\r\n", ahora, azar, dominio);
    if let Some(r) = &s.en_respuesta_a {
        let _ = write!(m, "In-Reply-To: {}\r\n", r);
    }
    if let Some(r) = &s.referencias {
        let _ = write!(m, "References: {}\r\n", r);
    }
    m.push_str("MIME-Version: 1.0\r\n");
    let limite = format!("solh-{}-{}", ahora, azar);
    if s.adjuntos.is_empty() {
        let _ = write!(
            m,
            "Content-Type: multipart/alternative; boundary=\"{}\"\r\n\r\n",
            limite
        );
        m.push_str(&parte_texto(&limite, "text/plain", &s.texto));
        if let Some(html) = &s.html {
            m.push_str(&parte_texto(&limite, "text/html", html));
        }
        let _ = write!(m, "--{}--\r\n", limite);
    } else {
        let limite_alt = format!("{}-alt", limite);
        let _ = write!(
            m,
            "Content-Type: multipart/mixed; boundary=\"{}\"\r\n\r\n",
            limite
        );
        let _ = write!(m, "--{}\r\n", limite);
        let _ = write!(
            m,
            "Content-Type: multipart/alternative; boundary=\"{}\"\r\n\r\n",
            limite_alt
        );
        m.push_str(&parte_texto(&limite_alt, "text/plain", &s.texto));
        if let Some(html) = &s.html {
            m.push_str(&parte_texto(&limite_alt, "text/html", html));
        }
        let _ = write!(m, "--{}--\r\n", limite_alt);
        for (nombre, tipo, datos) in &s.adjuntos {
            let _ = write!(m, "--{}\r\n", limite);
            let _ = write!(
                m,
                "Content-Type: {}; name=\"{}\"\r\n",
                tipo,
                nombre_seguro(nombre)
            );
            let _ = write!(
                m,
                "Content-Disposition: attachment; filename=\"{}\"\r\n",
                nombre_seguro(nombre)
            );
            m.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
            let codificado = STANDARD.encode(datos);
            for trozo in codificado.as_bytes().chunks(76) {
                m.push_str(&String::from_utf8_lossy(trozo));
                m.push_str("\r\n");
            }
        }
        let _ = write!(m, "--{}--\r\n", limite);
    }
    m.into_bytes()
}

pub(super) fn parte_texto(limite: &str, tipo: &str, cuerpo: &str) -> String {
    let mut s = String::new();
    let _ = write!(s, "--{}\r\n", limite);
    let _ = write!(s, "Content-Type: {}; charset=utf-8\r\n", tipo);
    s.push_str("Content-Transfer-Encoding: quoted-printable\r\n\r\n");
    let mut linea = 0usize;
    let mut caracteres = cuerpo.chars().peekable();
    while let Some(c) = caracteres.next() {
        if c == '\r' {
            continue;
        }
        if c == '\n' {
            s.push_str("\r\n");
            linea = 0;
            continue;
        }
        let al_final = matches!(caracteres.peek(), None | Some('\n') | Some('\r'));
        let trozo = if c == '=' {
            "=3D".to_string()
        } else if c == '\t' {
            if al_final {
                "=09".to_string()
            } else {
                "\t".to_string()
            }
        } else if c == ' ' {
            if al_final {
                "=20".to_string()
            } else {
                " ".to_string()
            }
        } else if (c as u32) < 0x20 || (c as u32) > 0x7e {
            c_escapado(c)
        } else {
            c.to_string()
        };
        if linea + trozo.len() > 73 {
            s.push_str("=\r\n");
            linea = 0;
        }
        s.push_str(&trozo);
        linea += trozo.len();
    }
    if !s.ends_with("\r\n") {
        s.push_str("\r\n");
    }
    let _ = write!(s, "--{}\r\n", limite);
    s
}

pub(super) fn c_escapado(c: char) -> String {
    if c == ' ' || c == '\t' {
        return format!("={:02X}", c as u32);
    }
    let mut b = [0u8; 4];
    c.encode_utf8(&mut b)
        .as_bytes()
        .iter()
        .map(|x| format!("={:02X}", x))
        .collect()
}

pub(super) fn nombre_seguro(nombre: &str) -> String {
    nombre
        .replace(['"', '\r', '\n'], "_")
        .chars()
        .take(120)
        .collect()
}

pub(super) fn direccion_formateada(nombre: &str, email: &str) -> String {
    if nombre.trim().is_empty() {
        return email.to_string();
    }
    let n = nombre.trim();
    if n.chars()
        .all(|c| c.is_ascii_alphanumeric() || " .-_".contains(c))
    {
        format!("{} <{}>", n, email)
    } else {
        format!("\"{}\" <{}>", nombre_seguro(n), email)
    }
}

pub(super) fn palabra_codificada(valor: &str) -> String {
    // Se parte en bloques que no superen los 75 caracteres de una palabra codificada.
    if valor.is_ascii() {
        return valor.replace(['\r', '\n'], " ");
    }
    let bytes = valor.as_bytes();
    let mut salida = String::new();
    for trozo in bytes.chunks(45) {
        if !salida.is_empty() {
            salida.push_str("\r\n ");
        }
        salida.push_str("=?UTF-8?B?");
        salida.push_str(&STANDARD.encode(trozo));
        salida.push_str("?=");
    }
    salida
}
