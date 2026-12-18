import { h } from './dom.js';

// Se mueven los controles existentes: conservan sus eventos y el estado de grabación.
export function crearBarraDispositivo({ escena, area, barra, rotar, foto, grabar, medios, descargas }) {
  const lateral = h('div', { class: 'nv-dispositivo-acciones', role: 'toolbar',
    'aria-label': 'Controles del dispositivo', 'aria-orientation': 'vertical', hidden: true });
  escena.append(lateral);

  function ajustar() {
    if (lateral.hidden) return;
    const carcasa = area.querySelector('.disp-marco .phone-shell');
    if (!carcasa) return;
    const marco = carcasa.getBoundingClientRect();
    const caja = escena.getBoundingClientRect();
    lateral.style.left = `${Math.max(8, Math.min(marco.right - caja.left + 12, caja.width - lateral.offsetWidth - 8))}px`;
    lateral.style.top = `${Math.max(8, Math.min(marco.top - caja.top + 16, caja.height - lateral.offsetHeight - 8))}px`;
  }

  function actualizar(conDispositivo) {
    escena.classList.toggle('nv-con-dispositivo', conDispositivo);
    lateral.hidden = !conDispositivo;
    if (conDispositivo) lateral.append(rotar, foto, grabar);
    else {
      barra.insertBefore(rotar, medios);
      barra.insertBefore(foto, descargas);
      barra.insertBefore(grabar, descargas);
    }
    ajustar();
  }

  actualizar(false);
  return { actualizar, ajustar };
}
