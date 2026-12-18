//! Archivos XLS, ODS y DOC mínimos armados a mano, para las pruebas del motor y del servicio (no se usan fuera de las pruebas).
use std::io::Write;

/// Un archivo compuesto (OLE) con esos flujos, como los que escriben Word y Excel 97-2003.
fn compuesto(flujos: &[(&str, &[u8])]) -> Vec<u8> {
    let mut c = cfb::CompoundFile::create(std::io::Cursor::new(Vec::new())).unwrap();
    for (nombre, datos) in flujos {
        c.create_stream(nombre).unwrap().write_all(datos).unwrap();
    }
    c.flush().unwrap();
    c.into_inner().into_inner()
}

fn registro(tipo: u16, datos: &[u8]) -> Vec<u8> {
    let mut r = tipo.to_le_bytes().to_vec();
    r.extend((datos.len() as u16).to_le_bytes());
    r.extend(datos);
    r
}

fn celda(fila: u16, col: u16, xf: u16) -> Vec<u8> {
    [fila.to_le_bytes(), col.to_le_bytes(), xf.to_le_bytes()].concat()
}

/// Un XLS (BIFF8) con una hoja «Ventas»: texto, números, un booleano, un error y una fecha (formato 14).
pub fn xls() -> Vec<u8> {
    let bof = |tipo: u16| {
        registro(
            0x0809,
            &[&0x0600u16.to_le_bytes()[..], &tipo.to_le_bytes(), &[0; 12]].concat(),
        )
    };
    let xf = |formato: u16| {
        registro(
            0x00E0,
            &[&0u16.to_le_bytes()[..], &formato.to_le_bytes(), &[0; 16]].concat(),
        )
    };
    let sst = {
        let mut d = [2u32.to_le_bytes(), 2u32.to_le_bytes()].concat();
        for t in ["Producto", "Mate & bombilla"] {
            d.extend((t.len() as u16).to_le_bytes());
            d.push(0);
            d.extend(t.as_bytes());
        }
        registro(0x00FC, &d)
    };
    let nombre = "Ventas";
    let hoja_en = |pos: u32| {
        registro(
            0x0085,
            &[
                &pos.to_le_bytes()[..],
                &[0, 0, nombre.len() as u8, 0],
                nombre.as_bytes(),
            ]
            .concat(),
        )
    };
    let mut globales = [
        bof(0x0005),
        registro(0x0042, &1200u16.to_le_bytes()),
        xf(0),
        xf(14),
        sst,
    ]
    .concat();
    let largo = globales.len() + hoja_en(0).len() + registro(0x000A, &[]).len();
    globales.extend(hoja_en(largo as u32));
    globales.extend(registro(0x000A, &[]));
    let numero = |f, c, xf, n: f64| {
        registro(
            0x0203,
            &[celda(f, c, xf), n.to_le_bytes().to_vec()].concat(),
        )
    };
    let hoja = [
        bof(0x0010),
        registro(
            0x0200,
            &[
                &0u32.to_le_bytes()[..],
                &3u32.to_le_bytes(),
                &0u16.to_le_bytes(),
                &3u16.to_le_bytes(),
                &[0, 0],
            ]
            .concat(),
        ),
        registro(
            0x00FD,
            &[celda(0, 0, 0), 0u32.to_le_bytes().to_vec()].concat(),
        ),
        registro(
            0x00FD,
            &[celda(1, 0, 0), 1u32.to_le_bytes().to_vec()].concat(),
        ),
        numero(1, 1, 0, 1250.5),
        registro(0x0205, &[celda(1, 2, 0), vec![1, 0]].concat()),
        registro(0x0205, &[celda(2, 2, 0), vec![0x07, 1]].concat()),
        numero(2, 0, 1, 45366.0),
        registro(0x000A, &[]),
    ]
    .concat();
    compuesto(&[("/Workbook", &[globales, hoja].concat())])
}

/// Un ODS con dos hojas, una de ellas con una fecha, y otra de nombre inválido para XLSX.
pub fn ods() -> Vec<u8> {
    let contenido = r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:body><office:spreadsheet>
<table:table table:name="Gastos"><table:table-row><table:table-cell office:value-type="string"><text:p>Fecha</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>Monto</text:p></table:table-cell></table:table-row>
<table:table-row><table:table-cell office:value-type="date" office:date-value="2024-03-15"><text:p>15/03/24</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="99.5"><text:p>99,5</text:p></table:table-cell></table:table-row></table:table>
<table:table table:name="a/b:c"><table:table-row><table:table-cell office:value-type="boolean" office:boolean-value="true"><text:p>VERDADERO</text:p></table:table-cell></table:table-row></table:table>
</office:spreadsheet></office:body></office:document-content>"#;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.start_file(
        "mimetype",
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
    )
    .unwrap();
    z.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .unwrap();
    z.start_file("content.xml", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(contenido.as_bytes()).unwrap();
    z.start_file(
        "META-INF/manifest.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#).unwrap();
    z.finish().unwrap().into_inner()
}

/// Un DOC (Word 97) con el texto en dos tramos: uno en 8 bits (cp1252) y otro en UTF-16.
pub fn doc_con(tramos: &[(&str, bool)], banderas: u16, ident: u16, corrimiento: u32) -> Vec<u8> {
    const TEXTO: usize = 2048;
    let mut fib = vec![0u8; 32];
    fib[0..2].copy_from_slice(&ident.to_le_bytes());
    fib[2..4].copy_from_slice(&0x00C1u16.to_le_bytes());
    fib[0x0A..0x0C].copy_from_slice(&(banderas | 0x0200).to_le_bytes());
    fib.extend(14u16.to_le_bytes());
    fib.extend([0; 28]);
    let total: usize = tramos.iter().map(|(t, _)| t.chars().count()).sum();
    let mut lw = vec![0u8; 88];
    lw[12..16].copy_from_slice(&(total as u32).to_le_bytes());
    fib.extend(22u16.to_le_bytes());
    fib.extend(lw);
    let mut fc_lcb = vec![0u8; 93 * 8];
    // el texto y la tabla de tramos
    let (mut datos, mut cps, mut pcds, mut cp) = (Vec::new(), vec![0u32], Vec::new(), 0u32);
    for (t, ocho) in tramos {
        let pos = TEXTO + datos.len();
        let fc = if *ocho {
            datos.extend(t.chars().map(|c| match c {
                '€' => 0x80,
                '“' => 0x93,
                '”' => 0x94,
                c => c as u8,
            }));
            0x4000_0000 | (pos as u32 * 2)
        } else {
            datos.extend(t.encode_utf16().flat_map(u16::to_le_bytes));
            pos as u32
        };
        cp += t.chars().count() as u32;
        cps.push(cp);
        pcds.extend([&[0u8, 0][..], &(fc + corrimiento).to_le_bytes(), &[0, 0]].concat());
    }
    let plc: Vec<u8> = cps
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .chain(pcds)
        .collect();
    let clx = [
        &[0x01u8, 2, 0, 0xAA, 0xBB][..],
        &[0x02],
        &(plc.len() as u32).to_le_bytes(),
        &plc,
    ]
    .concat();
    fc_lcb[264..268].copy_from_slice(&16u32.to_le_bytes());
    fc_lcb[268..272].copy_from_slice(&(clx.len() as u32).to_le_bytes());
    fib.extend(0x5Du16.to_le_bytes());
    fib.extend(fc_lcb);
    fib.resize(TEXTO, 0);
    fib.extend(datos);
    let tabla = [vec![0u8; 16], clx].concat();
    compuesto(&[("/WordDocument", &fib), ("/1Table", &tabla)])
}

pub fn doc(tramos: &[(&str, bool)]) -> Vec<u8> {
    doc_con(tramos, 0, 0xA5EC, 0)
}
