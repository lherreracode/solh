# Docker sin root: la CLI, Compose y la app Docker hablan con el motor del usuario (docker-rootless.socket), no con el del sistema.
if [ -z "${DOCKER_HOST:-}" ] && [ -n "${XDG_RUNTIME_DIR:-}" ]; then
  export DOCKER_HOST="unix://$XDG_RUNTIME_DIR/docker.sock"
fi
