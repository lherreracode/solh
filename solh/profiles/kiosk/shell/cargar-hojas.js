// Carga hojas CSS bajo demanda. Solo una carga por ruta; los fallos/timeout se pueden reintentar.
export function crearCargadorHojas({ doc = document, timeoutMs = 3000 } = {}) {
  const hojas = new Map(); // href -> Promise de carga (solo las exitosas quedan)

  function cargarHojas(lista) {
    return Promise.all(lista.map(href => {
      const enCurso = hojas.get(href);
      if (enCurso) return enCurso;
      const promesa = new Promise(resolver => {
        const enlace = doc.createElement('link');
        enlace.rel = 'stylesheet';
        enlace.href = href;
        let listo = false, plazo = 0;
        const terminar = ok => {
          if (listo) return;
          listo = true;
          clearTimeout(plazo);
          if (!ok) {
            hojas.delete(href);
            enlace.remove();
          }
          resolver(ok);
        };
        enlace.addEventListener('load', () => terminar(true));
        enlace.addEventListener('error', () => terminar(false));
        plazo = setTimeout(() => terminar(false), timeoutMs);
        doc.head.append(enlace);
      });
      hojas.set(href, promesa);
      return promesa;
    }));
  }

  return { cargarHojas, _hojas: hojas };
}
