/** Comandos del Editor para la paleta (Ctrl+Mayús+P): nombre, atajo y acción de cada uno. */
import { CM, temaEsClaro } from '../editor-cm.js';

export function crearComandos({ E, elegirFtp, abrirArchivoDialogo, abrirCarpetaDialogo, abrirRapido, alternarAjuste, alternarDiff, alternarFormato, alternarTema, alternarVistaPrevia, cambiarLateral, cerrarPestana, cerrarProyecto, codigo, crearNuevo, decir, empezarCombinar, esHtml, esMarkdown, guardar, guardarComo, guardarTodo, mapa, modoDe, paneles, pintarLateral, refrescarArbol, vista, zoom }) {
  function comandos() {
    const t = E.activa, texto = t?.tipo === 'texto';
    return [
      ['Abrir carpeta…', abrirCarpetaDialogo, 'Ctrl+O'], ['Abrir archivo…', abrirArchivoDialogo], ['Explorador FTP o SFTP', elegirFtp], ['Ir a archivo…', abrirRapido, 'Ctrl+P'],
      ['Nuevo archivo…', () => crearNuevo('archivo'), 'Ctrl+N'], ['Nueva carpeta…', () => crearNuevo('carpeta'), 'Ctrl+Mayús+N'],
      texto && ['Guardar', () => guardar(), 'Ctrl+S'], texto && ['Guardar como…', () => guardarComo(), 'Ctrl+Mayús+S'],
      ['Guardar todo', () => guardarTodo().then(ok => ok && decir('Todo guardado.', 'ok')), 'Ctrl+Alt+S'],
      t && ['Cerrar pestaña', () => cerrarPestana(), 'Ctrl+W'],
      texto && ['Ir a la definición', () => codigo.definicion(), 'F12'], texto && ['Buscar referencias', () => codigo.referencias(), 'Mayús+F12'],
      texto && ['Renombrar símbolo…', () => codigo.renombrar(), 'F2'], texto && ['Formatear documento', () => codigo.formatear(), 'Mayús+Alt+F'],
      texto && ['Buscar y reemplazar en el archivo', () => { vista.focus(); CM.openSearchPanel(vista); }, 'Ctrl+F'],
      texto && ['Ir a la línea…', () => { vista.focus(); CM.gotoLine(vista); }, 'Ctrl+Alt+G'],
      texto && ['Siguiente problema', () => { vista.focus(); CM.nextDiagnostic(vista); }, 'Ctrl+Mayús+M'],
      ['Buscar en los archivos', () => cambiarLateral('buscar'), 'Ctrl+Mayús+F'],
      ['Mostrar u ocultar el explorador', () => { E.panelLateral = !E.panelLateral; pintarLateral(); vista.requestMeasure(); }, 'Ctrl+B'],
      ['Cambios de git', () => cambiarLateral('git'), 'Ctrl+Mayús+G'],
      E.proyecto && ['Mapa del proyecto', () => mapa.abrir(), 'Ctrl+Alt+M'],
      ['Mostrar u ocultar la terminal', () => paneles.alternarTerminal(), 'Ctrl+J'], ['Nueva terminal en el proyecto', () => paneles.alternarTerminal(true).then(() => paneles.nuevaTerminal())],
      ['Mostrar u ocultar el agente de IA', () => paneles.alternarAgente(), 'Ctrl+I'], t && !t.remoto && ['Mencionar el archivo al agente', () => paneles.mencionarActivo()],
      texto && !t.remoto && E.git?.repo && [t.diff ? 'Ocultar cambios contra el último commit' : 'Ver cambios contra el último commit', () => alternarDiff()],
      texto && [t.remoto ? 'Comparar con la versión del servidor' : 'Comparar con la versión del disco', () => empezarCombinar(t)],
      E.proyecto && E.git && !E.git.repo && ['Iniciar repositorio de git', () => cambiarLateral('git')],
      esMarkdown(t) && ['Vista previa de Markdown al lado', alternarVistaPrevia, 'Ctrl+Mayús+V'],
      esMarkdown(t) && [modoDe(t) === 'formato' ? 'Markdown: volver a editar' : 'Markdown: ver con formato', alternarFormato],
      esHtml(t) && ['Vista previa de HTML al lado', alternarVistaPrevia, 'Ctrl+Mayús+V'],
      esHtml(t) && [modoDe(t) === 'formato' ? 'HTML: volver a editar' : 'HTML: ver como página', alternarFormato],
      E.proyecto && ['Cerrar proyecto', () => cerrarProyecto()],
      ['Ajuste de línea', () => alternarAjuste(), 'Alt+Z'],
      ['Aumentar el texto', () => zoom(1), 'Ctrl++'], ['Reducir el texto', () => zoom(-1), 'Ctrl+-'], ['Tamaño de texto normal', () => zoom(0), 'Ctrl+0'],
      [temaEsClaro() ? 'Usar tema oscuro' : 'Usar tema claro', () => alternarTema()],
      E.proyecto && ['Actualizar el explorador', () => refrescarArbol()],
    ].filter(Boolean).map(([nombre, accion, atajo]) => ({ nombre, accion, atajo }));
  }
  return comandos;
}
