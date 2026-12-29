import socket,subprocess,os,pathlib,sys,time
base=pathlib.Path(os.environ['HUA_OUT']).resolve()
for audio in [False,True]:
 home=base/('Audio' if audio else 'Screen')
 env=dict(os.environ,HUALINK_IP='127.0.0.1',HUALINK_IF='4294967295',HUALINK_TEST='1',HUALINK_NAME='Test',GST_PLUGIN_SYSTEM_PATH_1_0=str(home/'lib/gstreamer-1.0'),GST_REGISTRY_FORK='no',GST_REGISTRY=str(pathlib.Path('gst.bin').resolve()),AirPlayReceiver__Instance='Test',AirPlayReceiver__AirTunesPort='18760',AirPlayReceiver__DeviceMacAddress='02:01:02:03:04:05')
 args=[home/'AirPlay.exe'] if audio else [home/'uxplay.exe','-n','Test','-nh','-p','18760','-pin','-vs','d3d11videosink','-as','wasapi2sink','-avdec']
 with socket.socket() as owned:
  owned.setsockopt(socket.SOL_SOCKET,socket.SO_EXCLUSIVEADDRUSE,1)
  owned.bind(('127.0.0.1',18760 if audio else 18761))
  owned.listen()
  p=subprocess.run(args,env=env,cwd=home,capture_output=True,timeout=12,creationflags=subprocess.CREATE_NO_WINDOW)
  assert p.returncode!=0 and b'HUA_READY' not in p.stderr
  print(home.name,'conflict rejected',p.returncode)
