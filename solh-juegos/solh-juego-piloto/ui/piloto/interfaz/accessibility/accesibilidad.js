// Accesibilidad de la interfaz (etapa 16): foco visible, regiones aria-live, contraste y movimiento reducido.
import { prefiereReducidos } from '../animations/animaciones.js';

/** Aplica las preferencias de accesibilidad al contenedor sin tocar el resto de la página. */
export function aplicarPreferencias(raiz, ajustes = {}) {
  const a = ajustes.accesibilidad ?? ajustes ?? {};
  const reducidos = !!a.reducirMovimiento || prefiereReducidos();
  raiz.dataset.reducidos = String(reducidos);
  raiz.dataset.foco = String(a.focoVisible !== false);
  raiz.dataset.contraste = String(!!a.altoContraste);
  raiz.dataset.destellos = String(a.sinDestellos === true);
  raiz.classList.toggle('lh-alto-contraste', !!a.altoContraste);
  return { reducidos, altoContraste: !!a.altoContraste, sinDestellos: a.sinDestellos === true };
}

/** Crea el sistema de foco: guarda el elemento previo al entrar en una pantalla y lo restaura al volver. */
export function crearFoco(raiz) {
  let ultimo = null;
  return {
    recordar() {
      const activo = document.activeElement;
      if (activo && raiz.contains(activo)) ultimo = activo;
    },
    enfocarse(nodo) {
      const destino = nodo?.querySelector?.('[data-autofocus]') ?? nodo?.querySelector?.('h1, h2, button:not([disabled])') ?? nodo;
      if (destino?.focus) destino.focus({ preventScroll: true });
    },
    restaurar() {
      if (ultimo?.isConnected) { ultimo.focus({ preventScroll: true }); ultimo = null; }
    },
  };
}

/** Anuncia un mensaje con aria-live; el mismo texto dos veces se separa con un carácter invisible. */
export function crearAnuncios(raiz) {
  const n = document.createElement('div');
  n.className = 'lh-sr';
  n.setAttribute('aria-live', 'polite');
  n.setAttribute('aria-atomic', 'true');
  n.style.cssText = 'position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%);white-space:nowrap';
  raiz.append(n);
  let previo = '';
  return mensaje => {
    const texto = String(mensaje);
    n.textContent = texto === previo ? texto + '\u200b' : texto;
    previo = n.textContent;
  };
}

/** Comprueba el contraste de dos colores hexadecimales (WCAG). Devuelve la razón y si llega a AA (4.5:1). */
export function contraste(fondo, texto) {
  const rgb = c => {
    const s = String(c).replace('#', '');
    const v = s.length === 3 ? [...s].map(x => x + x) : [s.slice(0, 2), s.slice(2, 4), s.slice(4, 6)];
    return v.map(x => parseInt(x, 16) / 255).map(x => x <= .03928 ? x / 12.92 : ((x + .055) / 1.055) ** 2.4);
  };
  const lum = c => rgb(c).reduce((a, x, i) => a + x * [.2126, .7152, .0722][i], 0);
  const a = lum(fondo), b = lum(texto);
  const razon = (Math.max(a, b) + .05) / (Math.min(a, b) + .05);
  return { razon, aa: razon >= 4.5, aaa: razon >= 7 };
}

/** Instala la navegación por teclado común: Escape cierra diálogos y devuelve al menú, F1 muestra ayuda. */
export function instalarTeclado(raiz, { alEscape = () => {}, alAyuda = () => {} } = {}) {
  function tecla(e) {
    if (e.key === 'F1') { e.preventDefault(); alAyuda(); }
    else if (e.key === 'Escape' && !raiz.querySelector('.lh-dialogo-fondo')) { e.preventDefault(); alEscape(); }
  }
  raiz.addEventListener('keydown', tecla);
  return () => raiz.removeEventListener('keydown', tecla);
}

