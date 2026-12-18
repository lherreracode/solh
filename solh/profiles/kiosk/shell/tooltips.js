// Una sola ayuda flotante para los controles del escritorio y sus aplicaciones.
const selector = '[data-tooltip]';

export function iniciarTooltips() {
  const globo = document.createElement('div');
  globo.className = 'solh-tooltip';
  globo.id = 'solh-tooltip';
  globo.setAttribute('role', 'tooltip');
  globo.setAttribute('popover', 'manual');
  globo.hidden = true;
  const contenido = document.createElement('div');
  contenido.className = 'solh-tooltip-texto';
  globo.append(contenido);
  document.body.append(globo);

  const etiquetas = new WeakMap();
  let origen;
  let puntero;
  let espera;

  function ocultar() {
    clearTimeout(espera);
    const ids = origen?.getAttribute('aria-describedby')?.split(/\s+/);
    if (ids?.includes(globo.id)) {
      const restantes = ids.filter(id => id && id !== globo.id);
      if (restantes.length) origen.setAttribute('aria-describedby', restantes.join(' '));
      else origen.removeAttribute('aria-describedby');
    }
    if (!globo.hidden) globo.hidePopover?.();
    globo.hidden = true;
    origen = null;
  }

  function colocar() {
    if (!origen?.isConnected || !origen.dataset.tooltip?.trim() || !origen.getClientRects().length ||
        origen.closest('.dock.reordenando, [inert]')) {
      ocultar();
      return;
    }

    const contenedor = document.fullscreenElement ?? document.body;
    if (globo.parentElement !== contenedor) contenedor.append(globo);
    const texto = origen.dataset.tooltip.trim();
    if (contenido.textContent !== texto) contenido.textContent = texto;
    if (globo.hidden) {
      globo.hidden = false;
      globo.showPopover?.();
    }

    const margen = 8;
    const separacion = 10;
    const ancla = origen.getBoundingClientRect();
    const { width, height } = globo.getBoundingClientRect();
    const ancho = document.documentElement.clientWidth;
    const alto = document.documentElement.clientHeight;
    const centro = ancla.left + ancla.width / 2;
    const espacioArriba = ancla.top - margen - separacion;
    const espacioAbajo = alto - ancla.bottom - margen - separacion;
    const arriba = height <= espacioArriba || (height > espacioAbajo && espacioArriba >= espacioAbajo);
    const x = Math.max(margen, Math.min(centro - width / 2, ancho - width - margen));
    const y = arriba ? ancla.top - separacion - height : ancla.bottom + separacion;
    const flecha = Math.max(12, Math.min(centro - x, width - 12));
    globo.style.left = `${x}px`;
    globo.style.top = `${Math.max(margen, Math.min(y, alto - height - margen))}px`;
    globo.style.setProperty('--tooltip-flecha-x', `${flecha}px`);
    if (height <= (arriba ? espacioArriba : espacioAbajo)) globo.dataset.lado = arriba ? 'arriba' : 'abajo';
    else delete globo.dataset.lado;
    if (origen.matches(':focus-visible') && origen.getAttribute('aria-label') !== texto) {
      const ids = origen.getAttribute('aria-describedby')?.match(/\S+/g) ?? [];
      if (!ids.includes(globo.id)) origen.setAttribute('aria-describedby', [...ids, globo.id].join(' '));
    }
  }

  function programar(ancla, demora) {
    if (ancla === origen) return;
    ocultar();
    if (!ancla?.dataset.tooltip?.trim()) return;
    origen = ancla;
    espera = setTimeout(colocar, demora);
  }

  function trasladarTitulo(el) {
    const titulo = el.getAttribute('title');
    if (!(el instanceof HTMLElement) || titulo === null) return;
    el.dataset.tooltip = titulo;
    el.removeAttribute('title');
    if (el.matches('button, a, [role="button"]') && !el.textContent.trim() &&
        !el.hasAttribute('aria-labelledby') && !el.querySelector('img[alt]:not([alt=""])') &&
        (!el.hasAttribute('aria-label') || el.getAttribute('aria-label') === etiquetas.get(el))) {
      if (!titulo) {
        el.removeAttribute('aria-label');
        etiquetas.delete(el);
        return;
      }
      el.setAttribute('aria-label', titulo);
      etiquetas.set(el, titulo);
    }
  }

  function revisar(el) {
    if (!(el instanceof HTMLElement)) return;
    trasladarTitulo(el);
    el.querySelectorAll('[title]').forEach(nodo => {
      if (nodo instanceof HTMLElement) trasladarTitulo(nodo);
    });
  }

  revisar(document.body);
  new MutationObserver(cambios => {
    for (const cambio of cambios) {
      if (cambio.type === 'attributes') trasladarTitulo(cambio.target);
      else cambio.addedNodes.forEach(revisar);
    }
    if (origen && !origen.isConnected) {
      ocultar();
      if (puntero) {
        const destino = document.elementFromPoint(puntero.x, puntero.y);
        programar(destino?.closest(selector), 450);
      }
    } else if (origen && !globo.hidden && cambios.some(c => c.target === origen)) colocar();
  }).observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['title', 'data-tooltip'] });

  document.addEventListener('pointerover', e => {
    if (e.pointerType === 'touch' || e.buttons) return;
    puntero = { x: e.clientX, y: e.clientY };
    programar(e.target.closest(selector), 450);
  }, true);
  document.addEventListener('pointermove', e => {
    if (puntero) puntero = { x: e.clientX, y: e.clientY };
  }, true);
  document.addEventListener('pointerout', e => {
    if (!(e.relatedTarget instanceof Element)) {
      puntero = null;
      ocultar();
    }
  }, true);
  document.addEventListener('focusin', e => {
    if (e.target.matches(':focus-visible')) programar(e.target.closest(selector), 180);
  });
  document.addEventListener('focusout', ocultar);
  document.addEventListener('keydown', e => {
    if (e.key === 'Escape') ocultar();
  });
  for (const evento of ['pointerdown', 'contextmenu', 'dragstart', 'scroll', 'fullscreenchange', 'toggle']) {
    document.addEventListener(evento, e => {
      if (e.target !== globo) ocultar();
    }, true);
  }
  window.addEventListener('blur', ocultar);
  window.addEventListener('resize', ocultar);
}
