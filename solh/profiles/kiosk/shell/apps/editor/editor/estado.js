// Barra de estado del Editor: posición, lenguaje, fin de línea, problemas, servidor de lenguaje, rama de git y cambios sin guardar.

export function crearBarraEstado({ E, vista, estado, h, ico, CM, nombreLenguaje, contarProblemas, dialogoInstalar, dialogoErrorLsp, alternarDiff, menuRamas }) {
  function pintar() {
    const t = E.activa, sucios = E.pestanas.filter(x => x.sucio).length;
    const partes = [];
    if (t?.tipo === 'texto') {
      const s = vista.state, sel = s.selection.main, l = s.doc.lineAt(sel.head);
      partes.push(h('button', { type: 'button', class: 'ed-ir', title: 'Ir a la línea (Ctrl+Alt+G)', texto: `Ln ${l.number}, Col ${sel.head - l.from + 1}${sel.empty ? '' : ` (${sel.to - sel.from} seleccionados)`}`, onclick: () => { vista.focus(); CM.gotoLine(vista); } }),
        h('span', { texto: nombreLenguaje(t.nombre) }), h('span', { texto: t.finLinea }), h('span', { texto: 'UTF-8' + (t.bom ? ' con BOM' : '') }));
      if (t.soloLectura) partes.push(h('span', { class: 'ed-etq', texto: 'Solo lectura' }));
      const pr = contarProblemas(s);
      if (pr.errores || pr.avisos) partes.push(h('button', { type: 'button', class: 'ed-problemas', title: 'Ir al siguiente problema (Ctrl+Mayús+M)', onclick: () => { vista.focus(); CM.nextDiagnostic(vista); } },
        pr.errores ? h('span', { class: 'err', texto: `✖ ${pr.errores}` }) : null, pr.avisos ? h('span', { class: 'av', texto: `⚠ ${pr.avisos}` }) : null));
      const sl = t.lsp;
      if (sl?.estado === 'listo') partes.push(h('span', { class: 'ed-lsp ok', title: `Servidor de lenguaje activo: ${sl.srv.nombre}` }, '● ', sl.srv.nombre));
      else if (sl?.estado === 'iniciando') partes.push(h('span', { class: 'ed-lsp', title: 'Iniciando el servidor de lenguaje…', texto: '○ iniciando…' }));
      else if (sl?.estado === 'no-instalado') partes.push(h('button', { type: 'button', class: 'ed-lsp falta', title: 'Sin el servidor no hay errores ni autocompletado inteligente', onclick: () => dialogoInstalar(sl.srv) }, `⚠ Falta el servidor de ${sl.srv.nombre}`));
      else if (sl?.estado === 'detenido' || sl?.estado === 'error') partes.push(h('button', { type: 'button', class: 'ed-lsp falta', title: sl.mensaje ?? '', onclick: () => dialogoErrorLsp(t) }, `⚠ ${sl.srv?.nombre ?? 'Servidor'}: ${sl.estado === 'error' ? 'error' : 'detenido'}`));
      if (E.git?.repo && !t.eliminado) partes.push(h('button', { type: 'button', class: 'ed-link', texto: t.diff ? 'Ocultar cambios' : 'Ver cambios', title: 'Compara con el último commit', onclick: () => alternarDiff() }));
    } else if (t) partes.push(h('span', { texto: t.nombre }));
    if (E.git?.repo) partes.unshift(h('button', { type: 'button', class: 'ed-rama', title: 'Rama actual: clic para cambiar', onclick: () => menuRamas() }, ico('rama'), E.git.rama + (E.git.adelante ? ` ↑${E.git.adelante}` : '') + (E.git.atras ? ` ↓${E.git.atras}` : '')));
    if (sucios) partes.push(h('span', { class: 'ed-etq aviso', texto: `${sucios} sin guardar` }));
    estado.replaceChildren(...partes, h('span', { class: 'ed-msg ' + (E.mensaje?.tipo ?? ''), role: 'status', texto: E.mensaje?.texto ?? '' }));
  }
  return { pintar };
}
