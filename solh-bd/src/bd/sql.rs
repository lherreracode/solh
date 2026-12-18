/// Parte un script en sentencias respetando cadenas, comentarios, comillas dobles, acentos graves y (PostgreSQL) `$$…$$`.
pub fn dividir(sql: &str, motor: &str) -> Vec<String> {
    let b: Vec<char> = sql.chars().collect();
    let (pg, my) = (motor == "postgres", motor == "mysql");
    let (mut salida, mut actual, mut real, mut i) = (Vec::new(), String::new(), false, 0usize);
    let copiar =
        |a: &mut String, desde: usize, hasta: usize| a.extend(b[desde..hasta.min(b.len())].iter());
    while i < b.len() {
        let c = b[i];
        let sig = b.get(i + 1).copied().unwrap_or('\0');
        if c == '\'' || c == '"' || (c == '`' && my) {
            let ini = i;
            i += 1;
            while i < b.len() {
                if (my && c != '`') && b[i] == '\\' {
                    i += 2;
                    continue;
                }
                if b[i] == c {
                    if b.get(i + 1) == Some(&c) {
                        i += 2;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            i = (i + 1).min(b.len());
            copiar(&mut actual, ini, i);
            real = true;
            continue;
        }
        if (c == '-' && sig == '-') || (c == '#' && my) {
            let ini = i;
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
            copiar(&mut actual, ini, i);
            continue;
        }
        if c == '/' && sig == '*' {
            let ini = i;
            let mut prof = 0;
            while i < b.len() {
                if b[i] == '/' && b.get(i + 1) == Some(&'*') {
                    prof += 1;
                    i += 2;
                    continue;
                }
                if b[i] == '*' && b.get(i + 1) == Some(&'/') {
                    prof -= 1;
                    i += 2;
                    if prof == 0 || !pg {
                        break;
                    }
                    continue;
                }
                i += 1;
            }
            copiar(&mut actual, ini, i);
            continue;
        }
        if pg && c == '$' {
            // etiqueta de cadena entre dólares: $$ o $nombre$
            let mut j = i + 1;
            while j < b.len() && (b[j].is_alphanumeric() || b[j] == '_') {
                j += 1;
            }
            if j < b.len()
                && b[j] == '$'
                && !(i > 0 && (b[i - 1].is_alphanumeric() || b[i - 1] == '_'))
                && (j == i + 1 || !b[i + 1].is_ascii_digit())
            {
                let etiqueta: Vec<char> = b[i..=j].to_vec();
                let mut k = j + 1;
                while k + etiqueta.len() <= b.len() && b[k..k + etiqueta.len()] != etiqueta[..] {
                    k += 1;
                }
                let fin = if k + etiqueta.len() <= b.len() {
                    k + etiqueta.len()
                } else {
                    b.len()
                };
                copiar(&mut actual, i, fin);
                real = true;
                i = fin;
                continue;
            }
        }
        if c == ';' {
            if real {
                salida.push(actual.trim().to_string());
            }
            actual.clear();
            real = false;
            i += 1;
            continue;
        }
        if !c.is_whitespace() {
            real = true;
        }
        actual.push(c);
        i += 1;
    }
    if real {
        salida.push(actual.trim().to_string());
    }
    salida.into_iter().filter(|s| !s.is_empty()).collect()
}

/// En solo lectura solo pasan las consultas. No es la barrera principal (esa la pone el motor, con cada sentencia en su propia transacción): evita
/// que un `SET`, un `BEGIN` o un `CALL` parezcan haber funcionado, y en SQLite cierra `ATTACH` y `VACUUM INTO`, que escriben archivos.
pub fn solo_lectura(motor: &str, sentencia: &str) -> Result<(), String> {
    // MySQL y MariaDB ejecutan lo que va dentro de estos comentarios, así que no se pueden saltar al buscar la primera palabra.
    if motor == "mysql" && (sentencia.contains("/*!") || sentencia.contains("/*M!")) {
        return Err("En solo lectura no se admiten comentarios ejecutables (/*! … */). Activa la escritura para ejecutarlos.".into());
    }
    let mut resto = sentencia;
    let palabra = loop {
        let palabra = primera_palabra(resto);
        // Una consulta puede empezar con paréntesis.
        match resto.trim_start().strip_prefix('(') {
            Some(r) => resto = r,
            None => break palabra,
        }
    };
    let admitida = match palabra.as_str() {
        "select" | "with" | "values" | "table" | "show" | "explain" => true,
        "describe" | "desc" => motor == "mysql",
        "pragma" => motor == "sqlite",
        _ => false,
    };
    if admitida {
        Ok(())
    } else {
        Err(format!("En solo lectura solo se admiten consultas (SELECT, SHOW, EXPLAIN…). Activa la escritura para ejecutar «{}».", palabra.to_uppercase()))
    }
}

/// Primera palabra de una sentencia, en minúsculas y sin comentarios iniciales.
pub fn primera_palabra(s: &str) -> String {
    let mut t = s.trim_start();
    loop {
        if t.starts_with("--") {
            t = t.split_once('\n').map_or("", |x| x.1).trim_start();
        } else if t.starts_with("/*") {
            t = t.split_once("*/").map_or("", |x| x.1).trim_start();
        } else {
            break;
        }
    }
    t.chars()
        .take_while(|c| c.is_alphabetic())
        .collect::<String>()
        .to_lowercase()
}

// ---------------------------------------------------------------- Ejecución
