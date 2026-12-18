import numpy as np, wave, zipfile, json, io
from pathlib import Path
R=22050
rng=np.random.default_rng(42)
def wav(x):
 b=io.BytesIO()
 with wave.open(b,'wb') as w:
  w.setnchannels(1);w.setsampwidth(2);w.setframerate(R);w.writeframes((np.clip(x,-1,1)*32767).astype('<i2').tobytes())
 return b.getvalue()
def effect(kind,i):
 d={'weapons':.22,'explosions':.9,'impacts':.15,'engines':1.2,'powerups':.55,'abilities':.8,'bosses':1.1,'interface':.14,'environment':3,'events':1.3}[kind]*(1+i*.035)
 t=np.arange(int(R*d))/R; f=160+45*i; noise=rng.uniform(-1,1,len(t)); env=np.minimum(t/.008,1)*np.exp(-t/(d*.27)); phase=2*np.pi*(f*t-f*.35*t*t/d)
 if kind in ('explosions','impacts','environment'): x=(.65*noise+.35*np.sin(phase))*env
 elif kind in ('powerups','events','interface'): x=np.sin(2*np.pi*f*2**(np.floor(t/d*4)/4)*t)*env
 else: x=(.65*np.sin(phase)+.2*np.sin(phase*2)+.15*noise)*env
 return wav(x*.55)
def music(i):
 bpm=100+i*4; beat=60/bpm; n=32; t=np.arange(int(R*beat*n))/R; x=np.zeros_like(t); scale=[0,3,5,7,10,12]; root=110*2**((i%5)/12)
 for k in range(n*2):
  a=int(k*beat*R/2); b=min(len(t),int((k+1)*beat*R/2)); u=np.arange(b-a)/R; f=root*2**(scale[(k*3+i+k//8)%6]/12); e=np.minimum(u/.012,1)*np.maximum(0,1-u/(beat/2)); x[a:b]+=.19*np.sin(2*np.pi*f*2*u)*e+.06*np.sin(2*np.pi*f*4*u)*e
 for k in range(n):
  a=int(k*beat*R); b=min(len(t),int((k+1)*beat*R)); u=np.arange(b-a)/R; f=root*2**([0,0,3,5][k//8]/12); x[a:b]+=.16*np.sin(2*np.pi*f*u)*np.minimum(u/.01,1)*np.exp(-u*3)+.14*np.sin(2*np.pi*(85*u-30*u*u))*np.exp(-u*24)*np.minimum(u/.003,1)
 return wav(x)
groups={'weapons':12,'explosions':10,'impacts':6,'engines':6,'powerups':8,'abilities':6,'bosses':8,'interface':10,'environment':8,'events':6}
names=['theme','hangar','ocean','jungle','desert','midnight','miniboss','poseidon','coloso','anubis','omega','mission-complete','game-over','victory','credits']
with zipfile.ZipFile('/mnt/data/LH-Piloto-Etapa-17.zip','w',zipfile.ZIP_DEFLATED) as z:
 manifest=[]
 for kind,count in groups.items():
  for i in range(count):
   p=f'sfx/{kind}/{kind}-{i+1:02}.wav';z.writestr(p,effect(kind,i));manifest.append(p)
 for i,name in enumerate(names):
  p=f'music/MUS-{i+1:02}-{name}.wav';z.writestr(p,music(i));manifest.append(p)
 z.writestr('manifest.json',json.dumps({'status':'prototype','sample_rate':R,'files':manifest},indent=2));z.write(__file__,'generar_audio_lh.py');z.writestr('README.txt','95 prototipos WAV mono PCM 16 bits, 22050 Hz. Musica: secuencias cortas originales, no pistas finales. Efectos numerados por categoria, requieren asignacion, escucha, mezcla y validacion. No todos los efectos son bucles. Generador requiere Python y NumPy solo para produccion de recursos, no para ejecutar el juego. No se ha probado en SOLH.')
with zipfile.ZipFile('/mnt/data/LH-Piloto-Etapa-17.zip') as z:
 assert z.testzip() is None
 print(len([p for p in z.namelist() if p.endswith('.wav')]),Path('/mnt/data/LH-Piloto-Etapa-17.zip').stat().st_size)
