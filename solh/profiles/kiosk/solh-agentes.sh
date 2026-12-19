# Carpetas donde la Tienda y el panel de agentes del Editor instalan herramientas como el usuario, sin sudo:
# ~/.npm-global/bin (OpenSpec, REA, Codex…), ~/.local/share/pnpm y ~/.local/bin (Gentle AI, Claude Code).
# La Terminal de SOLH abre una shell de login, que carga este archivo. Se agregan aunque todavía no existan: así lo instalado después
# se encuentra sin volver a abrir la Terminal.
for d in "$HOME/.local/share/pnpm" "$HOME/.npm-global/bin" "$HOME/.local/bin"; do
  case ":$PATH:" in
    *":$d:"*) ;;
    *) PATH="$d:$PATH" ;;
  esac
done
unset d
export PATH

# Open a local directory in the SOLH Editor without changing the shell's cwd.
edit() (
  # Un archivo es para el `edit` del sistema, si está instalado.
  if [ "$#" -eq 1 ] && [ -f "$1" ] && [ -x /usr/bin/edit ]; then
    /usr/bin/edit "$1"
    exit
  fi
  if [ "$#" -eq 1 ] && [ "$1" = "--help" ]; then
    printf '%s\n' 'Usage: edit [DIRECTORY]' 'Open DIRECTORY (default: .) as a project in the SOLH Editor.'
    exit 0
  fi
  if [ "$#" -gt 1 ]; then
    printf '%s\n' 'Usage: edit [DIRECTORY]' >&2
    exit 2
  fi
  dir=${1:-.}
  case "$dir" in /*) ;; *) dir="./$dir" ;; esac
  CDPATH= cd -P -- "$dir" || exit 1
  project=$(pwd -P) || exit 1
  encoded=$(printf '%s' "$project" | base64 | tr -d '\n') || exit 1
  printf '\033]778;solh-edit;%s\007' "$encoded"
)

# Open a local directory in the SOLH Files without changing the shell's cwd.
arch() (
  # Sin carpeta (o con opciones) sigue siendo `arch`, el comando que dice la arquitectura del equipo.
  case "$#:${1-}" in
    0:) command arch; exit ;;
    *:--help) ;;
    *:-*) command arch "$@"; exit ;;
  esac
  if [ "$#" -eq 1 ] && [ "$1" = "--help" ]; then
    printf '%s\n' 'Usage: arch DIRECTORY' 'Open DIRECTORY in SOLH Files. Without arguments, arch prints the machine architecture.'
    exit 0
  fi
  if [ "$#" -gt 1 ]; then
    printf '%s\n' 'Usage: arch DIRECTORY' >&2
    exit 2
  fi
  dir=${1:-.}
  case "$dir" in /*) ;; *) dir="./$dir" ;; esac
  CDPATH= cd -P -- "$dir" || exit 1
  project=$(pwd -P) || exit 1
  encoded=$(printf '%s' "$project" | base64 | tr -d '\n') || exit 1
  printf '\033]779;solh-arch;%s\007' "$encoded"
)
