//! Evaluador de aritmética para la calculadora del escritorio.
const SINTAXIS: &str = "Revisa la expresión.";
const RANGO: &str = "Número fuera de rango.";

pub fn calcular(texto: &str, grados: bool) -> Result<String, &'static str> {
    // También limita la profundidad de paréntesis y signos anidados.
    if texto.len() > 256 {
        return Err("La expresión es demasiado larga.");
    }
    let normalizado = texto
        .replace(',', ".")
        .replace('×', "*")
        .replace('÷', "/")
        .replace('−', "-");
    let mut entrada = normalizado.as_str();
    let valor = expresion(&mut entrada, grados)?;
    if !entrada.trim().is_empty() {
        return Err(SINTAXIS);
    }
    if valor == 0.0 {
        return Ok("0".into());
    }
    // Mostrar 15 cifras significativas para evitar residuos como 0.30000000000000004.
    let compacto = format!("{valor:.14e}");
    if (1e-6..1e15).contains(&valor.abs()) {
        let redondeado: f64 = compacto.parse().map_err(|_| RANGO)?;
        Ok(redondeado.to_string())
    } else {
        let (mantisa, exponente) = compacto.split_once('e').ok_or(RANGO)?;
        Ok(format!(
            "{}e{exponente}",
            mantisa.trim_end_matches('0').trim_end_matches('.')
        ))
    }
}

fn consumir(entrada: &mut &str, caracter: char) -> bool {
    *entrada = entrada.trim_start();
    if let Some(resto) = entrada.strip_prefix(caracter) {
        *entrada = resto;
        return true;
    }
    false
}

fn finito(valor: f64) -> Result<f64, &'static str> {
    if valor.is_finite() {
        Ok(valor)
    } else {
        Err(RANGO)
    }
}

fn expresion(entrada: &mut &str, grados: bool) -> Result<f64, &'static str> {
    let mut valor = termino(entrada, grados)?;
    loop {
        if consumir(entrada, '+') {
            valor = finito(valor + termino(entrada, grados)?)?;
        } else if consumir(entrada, '-') {
            valor = finito(valor - termino(entrada, grados)?)?;
        } else {
            return Ok(valor);
        }
    }
}

fn termino(entrada: &mut &str, grados: bool) -> Result<f64, &'static str> {
    let mut valor = factor(entrada, grados)?;
    loop {
        if consumir(entrada, '*') {
            valor = finito(valor * factor(entrada, grados)?)?;
        } else if consumir(entrada, '/') {
            let divisor = factor(entrada, grados)?;
            if divisor == 0.0 {
                return Err("No se puede dividir por cero.");
            }
            valor = finito(valor / divisor)?;
        } else {
            return Ok(valor);
        }
    }
}

fn factor(entrada: &mut &str, grados: bool) -> Result<f64, &'static str> {
    if consumir(entrada, '+') {
        return factor(entrada, grados);
    }
    if consumir(entrada, '-') {
        return Ok(-factor(entrada, grados)?);
    }
    let mut valor = atomo(entrada, grados)?;
    loop {
        if consumir(entrada, '!') {
            if valor.fract() != 0.0 || !(0.0..=170.0).contains(&valor) {
                return Err("El factorial admite enteros de 0 a 170.");
            }
            valor = (1..=valor as u32).fold(1.0, |a, n| a * f64::from(n));
        } else if consumir(entrada, '%') {
            valor /= 100.0;
        } else {
            break;
        }
    }
    if consumir(entrada, '^') {
        valor = finito(valor.powf(factor(entrada, grados)?))?;
    }
    Ok(valor)
}

fn atomo(entrada: &mut &str, grados: bool) -> Result<f64, &'static str> {
    if consumir(entrada, 'π') {
        return Ok(std::f64::consts::PI);
    }
    let texto = entrada.trim_start();
    let longitud = texto.bytes().take_while(u8::is_ascii_alphabetic).count();
    if longitud > 0 {
        let nombre = &texto[..longitud];
        *entrada = &texto[longitud..];
        if nombre == "e" {
            return Ok(std::f64::consts::E);
        }
        if !consumir(entrada, '(') {
            return Err(SINTAXIS);
        }
        let x = expresion(entrada, grados)?;
        if !consumir(entrada, ')') {
            return Err(SINTAXIS);
        }
        let angulo = if grados { x.to_radians() } else { x };
        let inverso = |v: f64| if grados { v.to_degrees() } else { v };
        return finito(match nombre {
            "sin" => angulo.sin(),
            "cos" => angulo.cos(),
            "tan" if angulo.cos().abs() < 1e-15 => return Err("Tangente indefinida."),
            "tan" => angulo.tan(),
            "asin" => inverso(x.asin()),
            "acos" => inverso(x.acos()),
            "atan" => inverso(x.atan()),
            "ln" => x.ln(),
            "log" => x.log10(),
            "sqrt" => x.sqrt(),
            "inv" if x == 0.0 => return Err("No se puede dividir por cero."),
            "inv" => x.recip(),
            _ => return Err(SINTAXIS),
        });
    }
    if consumir(entrada, '(') {
        let valor = expresion(entrada, grados)?;
        return if consumir(entrada, ')') {
            Ok(valor)
        } else {
            Err(SINTAXIS)
        };
    }

    let numero = entrada.trim_start();
    let mut fin = numero
        .bytes()
        .take_while(|b| b.is_ascii_digit() || *b == b'.')
        .count();
    if fin > 0 && matches!(numero.as_bytes().get(fin), Some(b'e' | b'E')) {
        fin += 1;
        if matches!(numero.as_bytes().get(fin), Some(b'+' | b'-')) {
            fin += 1;
        }
        fin += numero[fin..].bytes().take_while(u8::is_ascii_digit).count();
    }
    let valor = numero[..fin].parse::<f64>().map_err(|_| SINTAXIS)?;
    *entrada = &numero[fin..];
    finito(valor)
}

