/** Botón «Ejecutar» del Editor: qué archivos se pueden ejecutar y con qué orden se lanzan en la terminal del proyecto. */
import { citarRuta } from '../../../dom.js';

/**
 * Orden de terminal para ejecutar el archivo `nombre` (en su propia carpeta), según su primera línea; `null` si no es un script.
 * Con `#!` se usa ese intérprete (`#!/usr/bin/env python3` → `python3`, `#!/bin/bash -e` → `bash -e`), así no hace falta que el archivo
 * tenga permiso de ejecución. Sin `#!`, los `.sh` y `.bash` van con bash.
 */
export function ordenEjecutar(nombre, primeraLinea = '') {
  const archivo = citarRuta('./' + nombre);
  const shebang = /^#!\s*(\S+)(.*)$/.exec(primeraLinea.trim());
  if (shebang) {
    const [, programa, resto] = shebang;
    const args = resto.trim().split(/\s+/).filter(Boolean);
    // `env` busca el intérprete en el PATH: se usa ese nombre directamente (salvo `env -S …`, que se respeta tal cual).
    const interprete = programa.endsWith('/env') && args.length && !args[0].startsWith('-') ? args : [programa.split('/').pop(), ...args];
    // Solo caracteres que la shell no interpreta: una primera línea rara («#!/bin/bash ;rm …») no se convierte en otra orden.
    if (!/^[\w.+-]+$/.test(interprete[0] ?? '') || !interprete.every(a => /^[\w@%+=:,./-]+$/.test(a))) return null;
    return [...interprete, archivo].join(' ');
  }
  return /\.(sh|bash)$/i.test(nombre) ? `bash ${archivo}` : null;
}
