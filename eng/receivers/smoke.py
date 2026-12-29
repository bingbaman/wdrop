"""Only bind to loopback. Probe a real RTSP response, including the body."""
import os, socket, subprocess, time, pathlib, plistlib,sys
base=pathlib.Path(os.environ['HUA_OUT']).resolve()
def run(audio):
 home=base/('Audio' if audio else 'Screen')
 name='书房 · HUA'
 args=[home/'AirPlay.exe'] if audio else [home/'uxplay.exe','-n','HUA','-nh','-p','18760','-pin','-vs','d3d11videosink','-as','wasapi2sink','-avdec','-m','02:01:02:03:04:05']
 env=dict(os.environ,HUALINK_IP='127.0.0.1',HUALINK_IF='4294967295',HUALINK_TEST='1',HUALINK_NAME=name,GST_PLUGIN_SYSTEM_PATH_1_0=str(home/'lib/gstreamer-1.0'),GST_REGISTRY_FORK='no',GST_REGISTRY=str(pathlib.Path('gst.bin').resolve()),AirPlayReceiver__Instance=name,AirPlayReceiver__AirTunesPort='18760',AirPlayReceiver__DeviceMacAddress='02:01:02:03:04:05')
 p=subprocess.Popen(args,cwd=home,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW)
 try:
  for i in range(45):
   if p.poll()!=None:raise Exception('exited '+str(p.returncode))
   try:s=socket.create_connection(('127.0.0.1',18760 if audio else 18761),.16);break
   except OSError:time.sleep(.08)
  else:raise Exception('listener unavailable')
  with s:
   s.settimeout(3)
   s.sendall(b'GET /info RTSP/1.0\r\nCSeq: 1\r\nActive-Remote: 321\r\nUser-Agent: AirPlay/620.8.2\r\n\r\n')
   f=s.makefile('rb')
   status=f.readline()
   headers=dict(line.decode().lower().split(':',1) for line in iter(f.readline,b'\r\n') if b':' in line)
   assert b'200' in status,status
   data=f.read(int(headers['content-length']))
   meta=plistlib.loads(data)
   print(home.name,status.strip(),len(data),'name',meta.get('name'),'model',meta.get('model'))
   assert meta.get('name')==name
 finally:
  if p.poll()==None:p.kill()
  log=p.communicate(timeout=4)[0].decode(errors='replace')
  print('\n'.join(l[:145] for l in log.splitlines() if any(key in l.lower() for key in ['error','failed','hua_ready','missing','not found','warning','invalid','cannot','unable','gstreamer']))[:1000])
  if 'HUA_READY' not in log:print(log[:450])
  assert 'HUA_READY' in log
for audio in [False,True]:
 try:run(audio)
 except Exception as e:print('FAIL',repr(e));sys.exitcode=1
sys.exit(getattr(sys,'exitcode',0))
