export default async function ({ evaluar, captura, esperar }) {
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir', { detail: { id: 'ajustes', seccion: 'equipos' } }))`);
  for (let i = 0; i < 60; i++) {
    if (await evaluar(`!!document.querySelector('#app-ajustes input[autocomplete="current-password"]')`)) break;
    await esperar(100);
  }

  for (const ancho of [840, 390]) {
    const resultado = await evaluar(`(() => {
      const ventana = document.querySelector('#app-ajustes');
      if (!ventana) return 'No se abrió Ajustes';
      ventana.style.width = '${ancho}px';
      const cuerpo = ventana.querySelector('.aj-cuerpo');
      const tarjetas = [...cuerpo.querySelectorAll('.aj-enlace-tarjeta')];
      if (tarjetas.length !== 2) return 'Faltan las dos tarjetas de enlace';
      const [generar, usar] = tarjetas.map(tarjeta => tarjeta.getBoundingClientRect());
      if (${ancho} === 840 ? generar.top !== usar.top : generar.bottom > usar.top) {
        return 'Las tarjetas no se adaptan al ancho de la ventana';
      }
      if (cuerpo.scrollWidth > cuerpo.clientWidth) return 'Hay desplazamiento horizontal';
      if ([...cuerpo.querySelectorAll('input, select')].some(campo => !campo.labels.length)) {
        return 'Falta una etiqueta visible asociada a un campo';
      }
      return 'ok';
    })()`);
    if (resultado !== 'ok') throw new Error(resultado);
    await captura(`ajustes-equipos-${ancho}`);
  }
}
