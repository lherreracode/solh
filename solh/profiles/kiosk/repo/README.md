# Repositorio de SOLH

`solh.sources` es la fuente de apt que la imagen instala en `/etc/apt/sources.list.d/` apuntando a `https://solh.miraquehay.com/`.
`solh.gpg` (la **clave pública** que firma el repositorio) tiene que estar en esta carpeta al construir la imagen; no está versionada hasta que se cree la clave:

```bash
cd /var/www/html/SO/solh-repo && cargo build --release
./target/release/solh-repo clave-crear     # una sola vez; guardá una copia de ~/.config/solh-repo/gnupg
# …construir paquetes e indexar (ver solh-repo/README.md)…
cp repositorio/solh.gpg /var/www/html/SO/solh/profiles/kiosk/repo/solh.gpg
```

El repositorio, los paquetes y la herramienta viven fuera de `solh/`, en `solh-repo/` y en cada proyecto (por ejemplo `solh-discos/`).
