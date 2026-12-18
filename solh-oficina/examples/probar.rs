//! Utilidad de prueba (no se instala): `probar docx-parrafos F` | `docx-editar F INDICE TEXTO SALIDA` | `xlsx-resumen F` | `xlsx-vista F SALIDA HOJA FILAS COLS [COL ANCHO…]` | `xlsx-relleno F SALIDA HOJA RANGO COLOR|ninguno […]`.
use solh_oficina::{
    documento::Documento,
    guardado,
    hoja::{Libro, Valor},
    paquete::Paquete,
};
use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let abrir = |f: &str| {
        Paquete::leer(std::fs::File::open(f).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1)
        }))
        .unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1)
        })
    };
    match a.first().map(String::as_str) {
        Some("docx-parrafos") => {
            let d = Documento::abrir(abrir(&a[1])).unwrap();
            for (i, p) in d.parrafos().iter().enumerate() {
                println!("{i}: {p}");
            }
        }
        Some("docx-editar") => {
            let mut d = Documento::abrir(abrir(&a[1])).unwrap();
            d.editar_parrafo(a[2].parse().unwrap(), &a[3]).unwrap();
            guardado::guardar_copia(Path::new(&a[4]), &d.a_bytes().unwrap()).unwrap();
            println!("copia guardada");
        }
        Some("odt-parrafos") => {
            // odt-parrafos F: lista los párrafos de un ODT con su nivel de título y si se pueden editar
            let o = solh_oficina::odt::Odt::abrir(abrir(&a[1])).unwrap();
            for (i, p) in o.parrafos().iter().enumerate() {
                println!(
                    "{i}: {}{}{:?}",
                    if p.editable {
                        "[editable] "
                    } else {
                        "[solo lectura] "
                    },
                    p.nivel.map_or(String::new(), |n| format!("(título {n}) ")),
                    p.texto
                );
            }
        }
        Some("odt-editar") => {
            // odt-editar ENTRADA SALIDA INDICE TEXTO [INDICE TEXTO…]: edita el texto de párrafos sin formato y guarda una copia
            let mut o = solh_oficina::odt::Odt::abrir(abrir(&a[1])).unwrap();
            for par in a[3..].chunks(2) {
                o.poner_texto(par[0].parse().unwrap(), &par[1])
                    .unwrap_or_else(|e| {
                        eprintln!("{e}");
                        std::process::exit(1)
                    });
            }
            guardado::guardar_copia(Path::new(&a[2]), &o.a_bytes().unwrap()).unwrap();
            println!("copia guardada");
        }
        Some("docx-html") => {
            let d = Documento::abrir(abrir(&a[1])).unwrap();
            std::fs::write(
                &a[2],
                d.a_html(a.get(3).is_some_and(|x| x == "numerar")).unwrap(),
            )
            .unwrap();
        }
        Some("xlsx-editar") => {
            // xlsx-editar ENTRADA SALIDA HOJA CELDA TEXTO [CELDA TEXTO…]: aplica ediciones con el motor y escribe el XLSX con el guardado quirúrgico.
            use solh_oficina::{calculo::Calculadora, escribir_hoja, hoja::referencia};
            let mut p = abrir(&a[1]);
            let libro = Libro::abrir(&p).unwrap();
            let mut calc = Calculadora::nueva(libro.clone());
            let hoja: usize = a[3].parse().unwrap();
            for par in a[4..].chunks(2) {
                let (f, c) = referencia(&par[0]).expect("celda");
                let cambiadas = calc.establecer(hoja, f, c, &par[1]).unwrap();
                println!(
                    "{} = {}  → {} celdas cambiaron de valor",
                    par[0],
                    par[1],
                    cambiadas.len()
                );
            }
            escribir_hoja::guardar_cambios(&mut p, &libro, &calc.libro).unwrap();
            let bytes = p.a_bytes().unwrap();
            std::fs::write(&a[2], &bytes).unwrap();
            let releido = Libro::abrir(
                &solh_oficina::paquete::Paquete::leer(std::io::Cursor::new(bytes)).unwrap(),
            )
            .unwrap();
            let igual = releido
                .hojas
                .iter()
                .zip(&calc.libro.hojas)
                .all(|(x, y)| x.celdas == y.celdas);
            println!(
                "releído por el motor: {}",
                if igual {
                    "idéntico a lo editado"
                } else {
                    "DIFERENTE"
                }
            );
        }
        Some("xlsx-vista") => {
            // xlsx-vista ENTRADA SALIDA HOJA FILAS COLS [COLUMNA ANCHO…]: congela paneles y fija anchos de columna (columna desde 0) y escribe el XLSX.
            use solh_oficina::vista_hoja;
            let mut p = abrir(&a[1]);
            let hoja: usize = a[3].parse().unwrap();
            vista_hoja::congelar(&mut p, hoja, a[4].parse().unwrap(), a[5].parse().unwrap())
                .unwrap();
            for par in a[6..].chunks(2) {
                vista_hoja::ancho_columna(
                    &mut p,
                    hoja,
                    par[0].parse().unwrap(),
                    Some(par[1].parse().unwrap()),
                )
                .unwrap();
            }
            let bytes = p.a_bytes().unwrap();
            std::fs::write(&a[2], &bytes).unwrap();
            let q = solh_oficina::paquete::Paquete::leer(std::io::Cursor::new(bytes)).unwrap();
            println!("{:?}", vista_hoja::leer(&q, hoja).unwrap());
        }
        Some("xlsx-relleno") => {
            // xlsx-relleno ENTRADA SALIDA HOJA RANGO COLOR|ninguno [RANGO COLOR…]: aplica rellenos (en orden: el último prevalece) y escribe el XLSX.
            use solh_oficina::formato_numero;
            let mut p = abrir(&a[1]);
            let hoja: usize = a[3].parse().unwrap();
            for par in a[4..].chunks(2) {
                formato_numero::aplicar_relleno(
                    &mut p,
                    hoja,
                    &par[0],
                    (par[1] != "ninguno").then(|| par[1].as_str()),
                )
                .unwrap();
            }
            std::fs::write(&a[2], p.a_bytes().unwrap()).unwrap();
            println!(
                "{:?}",
                formato_numero::leer(
                    &solh_oficina::paquete::Paquete::leer(std::io::Cursor::new(
                        std::fs::read(&a[2]).unwrap()
                    ))
                    .unwrap(),
                    hoja
                )
                .unwrap()
            );
        }
        Some("xlsx-grafico") => {
            // xlsx-grafico ENTRADA SALIDA HOJA TIPO F0 C0 F1 C1 FILA COL ANCHO ALTO [TITULO]: agrega un gráfico (con encabezado) y escribe el XLSX.
            use solh_oficina::grafico;
            let mut p = abrir(&a[1]);
            let n = |i: usize| a[i].parse::<u32>().unwrap();
            let libro = solh_oficina::hoja::Libro::abrir(&p).unwrap();
            let nuevo = grafico::Nuevo {
                tipo: grafico::Tipo::de(&a[4]).unwrap(),
                titulo: a.get(13).cloned().unwrap_or_default(),
                rango: (n(5), n(6), n(7), n(8)),
                encabezado: true,
                ancla: (n(9), n(10), n(11), n(12)),
            };
            grafico::agregar(&mut p, a[3].parse().unwrap(), &nuevo, &libro).unwrap();
            std::fs::write(&a[2], p.a_bytes().unwrap()).unwrap();
            println!(
                "{:?}",
                grafico::listar(
                    &solh_oficina::paquete::Paquete::leer(std::io::Cursor::new(
                        std::fs::read(&a[2]).unwrap()
                    ))
                    .unwrap(),
                    a[3].parse().unwrap()
                )
                .unwrap()
            );
        }
        Some("nuevo") => {
            // nuevo xlsx|docx PLANTILLA SALIDA: escribe un archivo nuevo desde una plantilla.
            let bytes = if a[1] == "xlsx" {
                solh_oficina::nuevo::nuevo_xlsx(&a[2])
            } else {
                solh_oficina::nuevo::nuevo_docx(&a[2])
            }
            .unwrap();
            std::fs::write(&a[3], bytes).unwrap();
        }
        Some("xlsx-verificar") => {
            // Recalcula todas las fórmulas con el motor propio y compara con los valores que guardó la otra suite.
            use solh_oficina::calculo::Calculadora;
            let libro = Libro::abrir(&abrir(&a[1])).unwrap();
            let guardado: Vec<_> = libro
                .hojas
                .iter()
                .enumerate()
                .flat_map(|(h, hoja)| {
                    hoja.celdas.iter().filter(|(_, c)| c.formula.is_some()).map(
                        move |((f, c), x)| {
                            ((h, *f, *c), x.formula.clone().unwrap(), x.valor.clone())
                        },
                    )
                })
                .collect();
            let mut calc = Calculadora::nueva(libro);
            calc.recalcular_todo();
            let (mut bien, mut mal) = (0, 0);
            for ((h, f, c), formula, esperado) in &guardado {
                let obtenido = calc.libro.hojas[*h].celdas[&(*f, *c)].valor.clone();
                let igual = match (&esperado, &obtenido) {
                    (Valor::Num(x), Valor::Num(y)) => (x - y).abs() <= 1e-9 * x.abs().max(1.0),
                    (x, y) => *x == y,
                };
                if igual {
                    bien += 1;
                } else {
                    mal += 1;
                    if a.get(2).is_none_or(|x| x != "detalle") {
                        continue;
                    }
                    println!("DIFERENCIA {}!{}{}: ={formula}\n    LibreOffice: {esperado:?}\n    propio:      {obtenido:?}", calc.libro.hojas[*h].nombre, solh_oficina::formula::letras_de(*c), f + 1);
                }
            }
            if a.get(2).is_some_and(|x| x == "clases") {
                // Clasifica las diferencias sin mostrar valores: qué devolvió el motor propio y qué funciones tiene la fórmula.
                let mut clases: std::collections::BTreeMap<String, usize> = Default::default();
                for ((h, f, c), formula, esperado) in &guardado {
                    let obtenido = calc.libro.hojas[*h].celdas[&(*f, *c)].valor.clone();
                    let igual = match (&esperado, &obtenido) {
                        (Valor::Num(x), Valor::Num(y)) => (x - y).abs() <= 1e-9 * x.abs().max(1.0),
                        (x, y) => *x == y,
                    };
                    if igual {
                        continue;
                    }
                    let tipo = |v: &Valor| match v {
                        Valor::Error(e) => e.clone(),
                        Valor::Num(_) => "núm".into(),
                        Valor::Texto(t) if t.is_empty() => "texto vacío".into(),
                        Valor::Texto(_) => "texto".into(),
                        Valor::Bool(_) => "lógico".into(),
                        Valor::Vacio => "vacío".into(),
                    };
                    let mut funcs: Vec<String> = Vec::new();
                    let cs: Vec<char> = formula.chars().collect();
                    let mut i = 0;
                    while i < cs.len() {
                        if cs[i].is_alphabetic() {
                            let ini = i;
                            while i < cs.len()
                                && (cs[i].is_alphanumeric() || cs[i] == '.' || cs[i] == '_')
                            {
                                i += 1;
                            }
                            if cs.get(i) == Some(&'(') {
                                funcs.push(cs[ini..i].iter().collect::<String>().to_uppercase());
                            }
                        } else {
                            i += 1;
                        }
                    }
                    funcs.sort();
                    funcs.dedup();
                    *clases
                        .entry(format!(
                            "LibreOffice/Excel={} propio={} funciones=[{}]",
                            tipo(esperado),
                            tipo(&obtenido),
                            funcs.join(",")
                        ))
                        .or_default() += 1;
                }
                let mut v: Vec<_> = clases.into_iter().collect();
                v.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
                for (k, n) in v.iter().take(12) {
                    println!("  {n:5} × {k}");
                }
            }
            println!(
                "{} fórmulas: {bien} iguales, {mal} distintas",
                guardado.len()
            );
        }
        Some("xlsx-resumen") => {
            let p = abrir(&a[1]);
            println!(
                "macros={} externos={}",
                p.tiene_macros(),
                p.recursos_externos().len()
            );
            let l = Libro::abrir(&p).unwrap();
            for h in &l.hojas {
                let (f, c) = h.dimensiones();
                let formulas = h.celdas.values().filter(|c| c.formula.is_some()).count();
                let nums = h
                    .celdas
                    .values()
                    .filter(|c| matches!(c.valor, Valor::Num(_)))
                    .count();
                println!("hoja {:?}: {f} filas x {c} columnas, {} celdas, {formulas} fórmulas, {nums} números", h.nombre.chars().count(), h.celdas.len());
            }
            println!("truncado={}", l.truncado);
        }
        _ => eprintln!("uso: probar docx-parrafos|docx-editar|xlsx-resumen"),
    }
}
