"""Offline test. ffmpeg makes one silent AAC packet and a black H.264 sample, no speakers/display."""
import os,ctypes as c,subprocess as sp,pathlib
root=pathlib.Path(os.environ['HUA_OUT']).resolve()/'Screen'
os.environ['PATH']=str(root)+os.pathsep+os.environ['PATH']
os.environ.update(GST_PLUGIN_SYSTEM_PATH_1_0=str(root/'lib/gstreamer-1.0'),GST_REGISTRY_FORK='no',GST_REGISTRY=str(pathlib.Path('runtime-native.bin').resolve()))
dllpath=os.add_dll_directory(str(root))
av=c.CDLL(str(root/'lib/gstreamer-1.0/libgstlibav.dll'))
gst=c.CDLL(str(root/'libgstreamer-1.0-0.dll'))
app=c.CDLL(str(root/'libgstapp-1.0-0.dll'))
P,S,I,U=c.c_void_p,c.c_char_p,c.c_int,c.c_uint64
def fn(lib,n,r,*args):
 f=getattr(lib,'gst_'+n);f.argtypes=list(args);f.restype=r;return f
fn(gst,'init',None,P,P)(None,None)
for plugin in 'wasapi2sink d3d11videosink appsrc audioconvert audioresample volume avdec_aac avdec_alac h264parse avdec_h264 videoconvert'.split():
 obj=fn(gst,'element_factory_make',P,S,S)(plugin.encode(),None)
 assert obj,plugin
 fn(gst,'object_unref',None,P)(obj)
def test(pipeline,data):
 err=P()
 caps,graph=pipeline.split(b' ! ',1)
 p=fn(gst,'parse_launch',P,S,P)(b'appsrc format=time do-timestamp=true name=src caps="'+caps+b'" ! '+graph+b' ! appsink name=sink sync=false',c.byref(err))
 assert p and not err,pipeline
 src=fn(gst,'bin_get_by_name',P,P,S)(p,b'src')
 sink=fn(gst,'bin_get_by_name',P,P,S)(p,b'sink')
 state=fn(gst,'element_set_state',I,P,I)
 try:
  assert state(p,4)
  buf=fn(gst,'buffer_new_allocate',P,P,U,P)(None,len(data),None)
  assert fn(gst,'buffer_fill',U,P,U,S,U)(buf,0,data,len(data))==len(data)
  assert not fn(app,'app_src_push_buffer',I,P,P)(src,buf)
  fn(app,'app_src_end_of_stream',I,P)(src)
  sample=fn(app,'app_sink_try_pull_sample',P,P,U)(sink,4000000000)
  assert sample,pipeline
  output=fn(gst,'sample_get_buffer',P,P)(sample)
  return fn(gst,'buffer_get_size',U,P)(output)
 finally:state(p,1)
def gen(src,*args):
 return sp.check_output(['ffmpeg','-v','error','-f','lavfi','-i',src,*args,'pipe:1'])
aac=gen('anullsrc=r=44100:cl=stereo','-frames:a','1','-c:a','aac','-f','adts')
n=test(b'audio/mpeg,mpegversion=4,channels=2,rate=44100,stream-format=raw,codec_data=(buffer)1210 ! avdec_aac ! audioconvert ! audioresample ! volume ! audio/x-raw,format=S16LE',aac[7:])
print('AAC PCM bytes',n);assert n==4096
video=gen('color=black:s=320x180:r=10','-frames:v','2','-c:v','libx264','-pix_fmt','yuv420p','-f','h264')
n=test(b'video/x-h264,stream-format=byte-stream ! h264parse ! avdec_h264 ! videoconvert ! video/x-raw,format=BGRA',video)
print('H264 BGRA frame bytes',n);assert n==320*180*4
