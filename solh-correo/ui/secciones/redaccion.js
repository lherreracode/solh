// Correo — Redacción: remitente, firmas, autocompletado de destinatarios, adjuntos, borrador automático y envío.
// Lo que esta sección necesita de la ventana (estado, diálogos y lo que definen las otras secciones) llega en `ctx`.
import { api } from '../../../api.js';
import { bytes, h, ico } from '../../../dom.js';
import { fmtCompleta, leerArchivo } from './formato.js';

export function crearRedaccion(ctx) {
  // ------------------------------------------------------------------ Redacción

  function redactar({ respuesta = null, borrador = null, para = '' } = {}) {
    if (ctx.raiz.querySelector('.co-velo')) return;
    const cuentas = ctx.C.estado?.cuentas || [];
    if (!cuentas.length) { ctx.aviso('Sin cuentas', 'Configura una cuenta antes de redactar.'); return; }
    // Al responder se usa la cuenta que recibió el mensaje; si no, la abierta o la primera.
    const inicial = respuesta?.cuenta || borrador?.cuenta || (ctx.cuentaActual()?.id) || cuentas[0].id;
    const previo = respuesta?.referencias
      ? `${respuesta.referencias} ${respuesta.message_id || ''}`.trim()
      : (respuesta?.message_id || '');

    const campo = (etiqueta, valor) => {
      const entrada = h('input', { class: 'co-campo', type: 'text', value: valor ?? '', spellcheck: 'false', autocomplete: 'off' });
      return { caja: h('label', {}, h('span', { texto: etiqueta }), entrada), entrada };
    };
    // La identidad del remitente se elige aquí: en una bandeja unificada el destinatario de la cuenta
    // abierta no determina desde qué dirección debe salir el mensaje.
    const deSelect = h('select', { class: 'co-campo', 'aria-label': 'Remitente' },
      cuentas.map(c => h('option', { value: c.id, selected: c.id === inicial }, `${c.nombre || c.email} <${c.email}>`)));
    const deCaja = h('label', {}, h('span', { texto: 'De' }), deSelect);
    // Varias firmas por cuenta: el selector elige cuál se inserta. `firma` sigue siendo el texto de la
    // activa para cuentas migradas, así que el valor por defecto siempre coincide con la configuración.
    const firmasDe = id => cuentas.find(c => c.id === id)?.firmas || [];
    const activaDe = id => cuentas.find(c => c.id === id)?.firma_activa || '';
    const textoFirma = (id, fid) => (firmasDe(id).find(f => f.id === fid) || {}).texto || '';
    const firmaSelect = h('select', { class: 'co-campo', 'aria-label': 'Firma' });
    // `deSelect` aún no está en el DOM, así que su `.value` no refleja la opción marcada: se usa el id
    // calculado arriba. Lo mismo vale para fijar el valor del propio selector de firmas.
    let firmaId = activaDe(inicial);
    let firmaActual = textoFirma(inicial, firmaId);
    function pintarFirmas(idCuenta) {
      firmaSelect.replaceChildren(
        h('option', { value: '' }, 'Sin firma'),
        ...firmasDe(idCuenta).map(f => h('option', { value: f.id }, f.nombre || 'Firma')),
      );
      firmaSelect.value = firmaId;
    }
    pintarFirmas(inicial);
    const separadorFirma = '\n\n-- \n';
    const sustituirFirma = nueva => {
      // Al responder la firma va antes de la cita, así que no siempre está al final: se sustituye
      // donde aparezca (o se quita, si se elige «Sin firma») para no dejar dos firmas ni un «--» suelto.
      const bloque = separadorFirma + firmaActual;
      if (firmaActual && texto.value.includes(bloque)) {
        texto.value = texto.value.split(bloque).join(nueva ? separadorFirma + nueva : '');
      } else if (firmaActual && texto.value.includes(firmaActual)) {
        texto.value = texto.value.split(firmaActual).join(nueva ? separadorFirma + nueva : '');
      } else if (nueva && !texto.value.includes(nueva)) {
        texto.value = texto.value.trimEnd() + separadorFirma + nueva;
      }
      firmaActual = nueva;
    };
    firmaSelect.addEventListener('change', () => {
      firmaId = firmaSelect.value;
      sustituirFirma(textoFirma(deSelect.value, firmaId));
    });
    deSelect.addEventListener('change', () => {
      firmaId = activaDe(deSelect.value);
      pintarFirmas(deSelect.value);
      sustituirFirma(textoFirma(deSelect.value, firmaId));
    });
    const firmaCaja = h('label', {}, h('span', { texto: 'Firma' }), firmaSelect);

    const paraCampo = campo('Para', borrador?.para ?? (respuesta ? respuesta.de : para));
    const ccCampo = campo('CC', borrador?.cc ?? '');
    const ccoCampo = campo('CCO', borrador?.cco ?? '');
    const asuntoCampo = campo('Asunto', borrador?.asunto ?? (respuesta ? (respuesta.asunto || '').replace(/^\s*re:/i, 'Re: ') : ''));
    if (respuesta && !/^re:/i.test(asuntoCampo.entrada.value)) asuntoCampo.entrada.value = 'Re: ' + (respuesta.asunto || '');

    // Autocompletado de la libreta: se busca solo el último destinatario escrito (tras la última coma)
    // y se consulta bajo demanda, sin precargar los 5.000 contactos posibles.
    const sugerencias = h('div', { class: 'co-sugerencias', role: 'listbox', 'aria-label': 'Contactos sugeridos' });
    paraCampo.caja.append(sugerencias);
    let sugTemporizador = null;
    let sugRevision = 0;
    paraCampo.entrada.addEventListener('input', () => {
      const ultimo = paraCampo.entrada.value.split(',').at(-1).trim();
      clearTimeout(sugTemporizador);
      if (ultimo.length < 1) { sugerencias.replaceChildren(); return; }
      const revision = ++sugRevision;
      sugTemporizador = setTimeout(async () => {
        try {
          const r = await api('/api/correo/contactos', { params: { q: ultimo, limite: 6 } });
          if (revision !== sugRevision) return;
          sugerencias.replaceChildren(...(r.contactos || []).map(c => h('div', {
            class: 'co-sugerencia', role: 'option', tabindex: '-1',
            onclick: () => {
              const partes = paraCampo.entrada.value.split(',');
              partes[partes.length - 1] = ` ${c.nombre ? `"${c.nombre}" ` : ''}<${c.email}>`;
              paraCampo.entrada.value = partes.join(',').replace(/^\s+/, '');
              sugerencias.replaceChildren();
              paraCampo.entrada.focus();
            },
          }, h('span', { texto: c.nombre || c.email }), h('small', { texto: c.email }))));
        } catch { sugerencias.replaceChildren(); }
      }, 180);
    });
    paraCampo.entrada.addEventListener('blur', () => {
      ++sugRevision;
      setTimeout(() => sugerencias.replaceChildren(), 160);
    });

    const texto = h('textarea', { class: 'co-campo co-redaccion-cuerpo', spellcheck: 'true', placeholder: 'Escribe el mensaje…' });
    texto.value = borrador?.texto ?? (firmaActual ? `\n\n-- \n${firmaActual}` : '');
    if (respuesta && !borrador) {
      const cita = String(respuesta.texto || '').trim().split('\n').slice(0, 250).map(l => '> ' + l).join('\n');
      texto.value = (firmaActual ? `\n\n-- \n${firmaActual}\n` : '\n\n') + `El ${fmtCompleta(respuesta.fecha)}, ${respuesta.de} escribió:\n${cita}`;
      texto.setSelectionRange(0, 0);
    }

    const adjuntos = [];
    const chips = h('div', { class: 'co-lista-adjuntos', 'aria-label': 'Adjuntos del mensaje' });
    const entradaArchivos = h('input', {
      type: 'file', multiple: true, class: 'co-oculto',
      onchange: async e => {
        const archivos = [...e.target.files];
        e.target.value = '';
        for (const archivo of archivos) {
          if (adjuntos.length >= 20) { estado.textContent = 'Se admiten hasta 20 adjuntos.'; break; }
          try {
            const leido = await leerArchivo(archivo);
            if (adjuntos.reduce((s, a) => s + a.tamano, 0) + leido.tamano > 20 * 1024 * 1024) {
              estado.className = 'co-redaccion-estado mal';
              estado.textContent = 'Los adjuntos superan los 20 MB.';
              continue;
            }
            adjuntos.push(leido);
            pintarChips();
          } catch (error) { estado.textContent = error.message; }
        }
      },
    });
    const pintarChips = () => {
      chips.replaceChildren(...adjuntos.map((a, i) => h('span', { class: 'co-chip' },
        ico('adjunto'), h('span', { texto: a.nombre }), h('small', { texto: bytes(a.tamano) }),
        h('button', { type: 'button', 'aria-label': `Quitar ${a.nombre}`, onclick: () => { adjuntos.splice(i, 1); pintarChips(); } }, ico('cerrar')))));
    };

    const estado = h('span', { class: 'co-redaccion-estado', role: 'status' });
    let borradorId = borrador?.id || null;
    let ocupado = false;
    let cerrado = false;
    let temporizador = null;

    const contenido = () => ({
      ...(borradorId ? { id: borradorId } : {}),
      cuenta: deSelect.value,
      para: paraCampo.entrada.value.trim(),
      cc: ccCampo.entrada.value.trim(),
      cco: ccoCampo.entrada.value.trim(),
      asunto: asuntoCampo.entrada.value.trim(),
      texto: texto.value,
      en_respuesta_a: respuesta?.message_id || borrador?.en_respuesta_a || '',
      referencias: previo || borrador?.referencias || '',
    });
    const sucio = () => !!(paraCampo.entrada.value.trim() || asuntoCampo.entrada.value.trim() || texto.value.trim());

    async function autoguardar() {
      if (ocupado || !sucio()) return;
      try {
        const r = await api('/api/correo/borrador', { metodo: 'POST', json: contenido() });
        borradorId = r.id;
        if (!cerrado) estado.textContent = 'Borrador guardado.';
      } catch {
        if (!cerrado) estado.textContent = 'No se pudo guardar el borrador.';
      }
    }
    const programar = () => {
      clearTimeout(temporizador);
      temporizador = setTimeout(autoguardar, 1200);
    };
    for (const n of [paraCampo.entrada, ccCampo.entrada, ccoCampo.entrada, asuntoCampo.entrada, texto]) {
      n.addEventListener('input', programar);
    }

    const botonAdjuntar = h('button', {
      type: 'button', class: 'co-btn', title: 'Adjuntar archivos',
      onclick: () => entradaArchivos.click(),
    }, ico('adjunto'), h('span', { texto: 'Adjuntar' }));

    const enviar = h('button', {
      type: 'button', class: 'co-btn principal', texto: 'Enviar',
      onclick: () => enviarAhora(),
    });
    const cerrar = async (descartar = false) => {
      if (ocupado) return;
      clearTimeout(temporizador);
      if (!descartar && sucio()) {
        ocupado = true;
        await autoguardar();
        ocupado = false;
      }
      cerrado = true;
      velo.remove();
      ctx.ui?.buscar.focus?.();
    };

    async function enviarAhora() {
      if (ocupado) return;
      if (!paraCampo.entrada.value.trim() && !ccCampo.entrada.value.trim() && !ccoCampo.entrada.value.trim()) {
        estado.className = 'co-redaccion-estado mal';
        estado.textContent = 'Escribe al menos un destinatario.';
        paraCampo.entrada.focus();
        return;
      }
      // El criterio de esta etapa es explícito: antes de enviar se confirma desde qué cuenta sale y a
      // quién va. Con varias cuentas un `From` implícito podría revelar la identidad equivocada.
      const emisor = cuentas.find(c => c.id === deSelect.value);
      const destinos = [paraCampo.entrada.value.trim(), ccCampo.entrada.value.trim(), ccoCampo.entrada.value.trim()].filter(Boolean).join(', ');
      const aceptado = await ctx.confirmar('Confirmar envío',
        `Remitente: ${emisor?.nombre || ''} <${emisor?.email || deSelect.value}>\n\nDestinatarios: ${destinos}\n\nAsunto: ${asuntoCampo.entrada.value.trim() || '(sin asunto)'}`,
        [{ texto: 'Cancelar', valor: null }, { texto: 'Enviar', valor: 'si', principal: true }]);
      if (aceptado !== 'si') return;
      ocupado = true;
      enviar.disabled = true;
      estado.className = 'co-redaccion-estado';
      estado.textContent = 'Enviando…';
      try {
        // Si la firma elegida tiene HTML, se envía una parte HTML con el cuerpo escapado más la firma
        // saneada. El texto sin formato sigue siendo la parte principal, así que nada se pierde.
        const elegida = firmasDe(deSelect.value).find(f => f.id === firmaId);
        let htmlParte;
        if (elegida?.html) {
          const escapar = s => s.replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
          let cuerpo = texto.value;
          if (firmaActual) cuerpo = cuerpo.split(separadorFirma + firmaActual).join('').split(firmaActual).join('');
          htmlParte = `<div>${escapar(cuerpo.trim()).replace(/\n/g, '<br>')}</div>${elegida.html}`;
        }
        const r = await api('/api/correo/enviar', {
          metodo: 'POST',
          json: {
            ...contenido(),
            ...(htmlParte ? { html: htmlParte } : {}),
            ...(borradorId ? { borrador: borradorId } : {}),
            adjuntos: adjuntos.map(a => ({ nombre: a.nombre, tipo: a.tipo, datos: a.datos })),
          },
        });
        if (r.ok === false) {
          ocupado = false;
          enviar.disabled = false;
          estado.className = 'co-redaccion-estado mal';
          estado.textContent = r.error || 'No se confirmó el envío.';
          if (r.estado === 'pendiente') {
            // Aquí el mensaje NO salió: se guardó en la cola y se reintentará solo.
            await ctx.aviso('Envío guardado en la cola',
              `${r.error || 'No se pudo conectar con el servidor.'} Se reintentará al reconectar; también puedes hacerlo desde el historial de envíos.`);
          } else {
            await ctx.aviso('Puede que el mensaje haya salido', r.error || 'Revisa Enviados antes de volver a mandarlo.');
          }
          ctx.actualizarEstado();
          return;
        }
        await cerrar(true);
        ctx.barra(r.aviso || 'Mensaje enviado.');
      } catch (e) {
        ocupado = false;
        enviar.disabled = false;
        estado.className = 'co-redaccion-estado mal';
        estado.textContent = e.message;
      }
    }

    const cerrarBtn = h('button', { type: 'button', class: 'co-btn', texto: 'Cerrar y guardar', onclick: () => cerrar(false) });
    const panel = h('div', {
      class: 'co-redaccion', role: 'dialog', 'aria-modal': 'true', 'aria-label': respuesta ? 'Responder' : 'Nuevo mensaje',
      onkeydown: e => {
        if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); cerrar(false); }
        else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); enviarAhora(); }
        else if (e.key === 'Tab') {
          const foco = [...panel.querySelectorAll('button, input, textarea, select')].filter(x => !x.disabled && !x.classList.contains('co-oculto'));
          if (!foco.length) return;
          const i = foco.indexOf(document.activeElement);
          e.preventDefault();
          foco[(i + (e.shiftKey ? -1 : 1) + foco.length) % foco.length].focus();
        }
      },
    },
      h('h2', { texto: respuesta ? 'Responder' : 'Nuevo mensaje' }),
      h('div', { class: 'co-redaccion-campos' },
        deCaja, paraCampo.caja, ccCampo.caja, ccoCampo.caja, asuntoCampo.caja, firmaCaja),
      texto,
      chips, entradaArchivos,
      h('div', { class: 'co-redaccion-pie' },
        enviar, botonAdjuntar, cerrarBtn, estado));
    const velo = h('div', { class: 'co-velo', onpointerdown: e => { if (e.target === velo) cerrar(false); } }, panel);
    ctx.raiz.append(velo);
    (borrador ? texto : paraCampo.entrada).focus();
    if (borrador) texto.setSelectionRange(texto.value.length, texto.value.length);
  }

  return { redactar };
}
