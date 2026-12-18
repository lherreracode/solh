#!/usr/bin/env python3
"""Compatibilidad con el comando histórico; el render ahora es Node sin Pillow."""
from pathlib import Path
import subprocess
import sys

raiz = Path(__file__).resolve().parent
raise SystemExit(subprocess.call(['node', str(raiz / 'pintar-minijefes.mjs'), *sys.argv[1:]]))
