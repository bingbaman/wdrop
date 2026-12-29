# Local changes dated 2026-12-29. See THIRD_PARTY_NOTICES.md.
"""Run in work/ with ux (upstream Git checkout), ucrt64, dns_sd.h and runtime/ extracted."""
from pathlib import Path
import subprocess as sp, os, concurrent.futures, shutil, re
out=Path(os.environ['HUA_OUT']).resolve()/'Screen'
out.mkdir(exist_ok=False,parents=True)
os.environ['PATH']=str(Path('ucrt64/bin').resolve())+';'+os.environ['PATH']
def edit(name,*patches):
 s=sp.check_output(['git','-C','ux','show','HEAD:'+name]).decode()
 for a,b in patches:
  assert a in s,a
  s=s.replace(a,b)
 Path('ux',name).write_text(s,encoding='utf8')
edit('lib/netutils.c',('int family = use_ipv6 ? AF_INET6 : AF_INET;', '''const char *lan = getenv("HUALINK_IP");
    if (use_ipv6 || !lan || inet_addr(lan)==INADDR_ANY || inet_addr(lan)==INADDR_NONE) return -1;
    int family = AF_INET;'''),('sinptr->sin_addr.s_addr = INADDR_ANY;', 'sinptr->sin_addr.s_addr = inet_addr(lan);'))
edit('lib/dns_sd/dns_sd.c',('uint32_t interface_index = 0;', '''if (!getenv("HUALINK_IF") || !atoi(getenv("HUALINK_IF"))) return -1;
    uint32_t interface_index = (uint32_t)strtoul(getenv("HUALINK_IF"),NULL,10);'''))
edit('uxplay.cpp',
 ('extern "C" void audio_set_coverart(void *cls, const void *buffer, int buflen) {','''static void link_packet(const char *kind,const void *buf,int length) {
    if(!buf || length<=0 || length>3145728 || !getenv("HUALINK_PLAYER")) return;
    gchar *s=g_base64_encode((const guchar*)buf,length);
    fprintf(stderr,"%s %s\\n",kind,s);
    g_free(s);
 }
 extern "C" void audio_set_coverart(void *cls, const void *buffer, int buflen) {
    link_packet("HUA_ART",buffer,buflen);'''),
 ('    rtptime_start = *start;',r'''    fprintf(stderr,"HUA_TIME %u %u %u\n", *start, *curr, *end);
    rtptime_start = *start;'''),
 ('    std::string metadata_text = "";','''    link_packet("HUA_META",buffer,buflen+8);
    std::string metadata_text = "";'''),
 ('    if (open_connections == 0) {',r'''    if (open_connections == 0) {
        fprintf(stderr,"HUA_END\n");'''),
 ('\n      if (dacpfile.length()) {',r'''
      if(active_remote && dacp_id && getenv("HUALINK_PLAYER") && GetFileType(GetStdHandle(STD_ERROR_HANDLE))==FILE_TYPE_PIPE
          && strlen(active_remote)<=12 && strlen(dacp_id)<=16 && strspn(active_remote,"0123456789")==strlen(active_remote)
          && strspn(dacp_id,"0123456789abcdefABCDEF")==strlen(dacp_id)){
           fprintf(stderr,"HUA_REMOTE %s %s\n",dacp_id,active_remote);
      }
      if (dacpfile.length()) {'''),
 ('config_file = find_uxplay_config_file();','config_file = "";'),
 ('server_name = std::string(argv[i]);','''wchar_t label[100]; char utf8label[400];
            DWORD count=GetEnvironmentVariableW(L"HUALINK_NAME",label,100);
            if (!count || count>=100 || !WideCharToMultiByte(CP_UTF8,0,label,-1,utf8label,400,NULL,NULL)) exit(2);
            server_name = std::string(utf8label);'''),
 ('raop_start_httpd(raop, &raop_port);','if (raop_start_httpd(raop, &raop_port) < 0) exit(21);'),
 ('raop_start_httpd(raop, &port);','if (raop_start_httpd(raop, &port) < 0) exit(21);'),
 ('    geom.width_source = (int) width_source;', '    if (width && height) fprintf(stderr,"HUA_SIZE %u %u\\n", (unsigned)width, (unsigned)height);\n    if (width_source && height_source) fprintf(stderr,"HUA_SOURCE %u %u\\n", (unsigned)width_source, (unsigned)height_source);\n    geom.width_source = (int) width_source;'),
 ('if (missed_feedback_limit && missed_feedback > missed_feedback_limit) {', 'if (missed_feedback_limit && missed_feedback > missed_feedback_limit) {\n    fprintf(stderr, "HUA_EVENT heartbeat\\n");'),
 ('extern "C" void conn_reset (void *cls, int reason) {', 'extern "C" void conn_reset (void *cls, int reason) {\n    fprintf(stderr, "HUA_EVENT reset\\n");'),
 ('int margin = 10;', 'fprintf(stderr,"HUA_PIN %.4s\\n",pin); return;\n    int margin = 10;'),
 ('    reconnect:\n    compression_type', '    fprintf(stderr,"HUA_READY\\n");\n    reconnect:\n    compression_type'),
 *[('void '+kind+'_process (void *cls, raop_ntp_t *ntp, '+kind+'_decode_struct *data) {',
 'void '+kind+'_process (void *cls, raop_ntp_t *ntp, '+kind+'_decode_struct *data) {\n    static ULONGLONG pulse = 0; if (GetTickCount64() - pulse > 700) {pulse = GetTickCount64(); fprintf(stderr,"HUA_'+kind.upper()+'\\n");}') for kind in ['audio','video']])
# Probe the raw video sink independently of the window and negotiation size.
probe=r"""#include <stdio.h>
/* Only measure raw caps and decoded buffers. No mapping, copying or logging of payloads. */
typedef struct { gint64 start; guint count; } WdropRate;
static GstPadProbeReturn wdrop_output(GstPad *pad, GstPadProbeInfo *info, gpointer opaque) {
    WdropRate *r = (WdropRate *)opaque;
    if (GST_PAD_PROBE_INFO_TYPE(info) & GST_PAD_PROBE_TYPE_EVENT_DOWNSTREAM) {
        GstEvent *ev = GST_PAD_PROBE_INFO_EVENT(info);
        if (GST_EVENT_TYPE(ev) == GST_EVENT_CAPS) {
            GstCaps *caps = NULL;
            gst_event_parse_caps(ev, &caps);
            if (caps && gst_caps_get_size(caps)) {
                const GstStructure *st = gst_caps_get_structure(caps,0);
                gint w=0,h=0;
                if (gst_structure_get_int(st,"width",&w) && gst_structure_get_int(st,"height",&h))
                    fprintf(stderr,"HUA_DECODED %d %d\n",w,h);
            }
            r->start=0;
        }
    } else if (GST_PAD_PROBE_INFO_TYPE(info) & GST_PAD_PROBE_TYPE_BUFFER) {
        gint64 now=g_get_monotonic_time();
        if (!r->start || now-r->start>2500000) { r->start=now; r->count=0; }
        else if (++r->count && now-r->start>=1000000) {
            fprintf(stderr,"HUA_FRAMES %u %u\n", r->count, (unsigned)((now-r->start)/1000));
            r->start=now; r->count=0;
        }
    }
    return GST_PAD_PROBE_OK;
}"""
register=r"""            if (!jpeg_pipeline && !strcmp(videosink,"d3d11videosink")) {
                gchar *name = g_strdup_printf("%s_%s", videosink,renderer_type[i]->codec);
                GstElement *out = gst_bin_get_by_name(GST_BIN(renderer_type[i]->pipeline),name);
                g_free(name);
                if (out) {
                    GstPad *pad=gst_element_get_static_pad(out,"sink");
                    if (pad) {
                        gst_pad_add_probe(pad, GST_PAD_PROBE_TYPE_BUFFER | GST_PAD_PROBE_TYPE_EVENT_DOWNSTREAM,
                                          wdrop_output, g_new0(WdropRate,1), g_free);
                        gst_object_unref(pad);
                    }
                    gst_object_unref(out);
                }
            }"""
edit("renderers/video_renderer.c",
 ("static uintptr_t external_window_handle = 0;",probe+"\nstatic uintptr_t external_window_handle = 0;"),
 ("            g_assert (renderer_type[i]->pipeline);","            g_assert (renderer_type[i]->pipeline);\n"+register),
 ('if (strstr(err->message, "Output window was closed")) {',r'''fprintf(stderr,"HUA_EVENT %s\n", strstr(err->message,"Output window was closed") ? "window" : "video");
        if (strstr(err->message, "Output window was closed")) {'''))
edit('renderers/audio_renderer.c',
 ('#include <gst/gst.h>', '#include <stdio.h>\n#include <gst/gst.h>'),
 ('gst_message_parse_error (message, &err, &debug);', 'gst_message_parse_error (message, &err, &debug);\n    fprintf(stderr, "HUA_EVENT audio\\n");'))
edit('lib/raop_handlers.h',
 ('    logger_log(raop->logger, LOGGER_DEBUG, "TEARDOWN request,  96=%d, 110=%d", teardown_96, teardown_110);', '    if (teardown_110 || !teardown_96) fprintf(stderr,"HUA_EVENT teardown\\n");\n    logger_log(raop->logger, LOGGER_DEBUG, "TEARDOWN request,  96=%d, 110=%d", teardown_96, teardown_110);'))
edit('lib/httpd.c',
 ('                    httpd_remove_connection(httpd, connection, SOCKET_GET_ERROR());', '    fprintf(stderr, "HUA_EVENT socket\\n");\n                    httpd_remove_connection(httpd, connection, SOCKET_GET_ERROR());'))
obj=Path('obj')
obj.mkdir(exist_ok=True)
files=[f for folder in ['lib','lib/playfair','lib/fairplay_v2','lib/llhttp','lib/dns_sd','renderers'] for f in Path('ux',folder).glob('*.c')]+[Path('ux/uxplay.cpp')]
def build(src):
 cpp=src.suffix=='.cpp'
 o=obj/(src.stem+'.o')
 flags='-O2 -D_WIN32_WINNT=0x0A00 -DNOHOLD -DPLIST_210 -DPLIST_230 -DEXTERNAL_DNS_SD -DOPENSSL_API_COMPAT=0x10101000L -I. -Iux/lib/playfair -Iux/lib/fairplay_v2 -Iux/lib/llhttp -Iucrt64/include/gstreamer-1.0 -Iucrt64/include/glib-2.0 -Iucrt64/lib/glib-2.0/include -Iucrt64/include/orc-0.4'.split()
 if not cpp: flags+=['-std=gnu11','-DSTANDALONE','-DTARGET_POSIX','-D_FILE_OFFSET_BITS=64']
 else:flags+=['-std=gnu++17']
 if not o.exists() or o.stat().st_mtime < src.stat().st_mtime:
  sp.run(['g++' if cpp else 'gcc',*flags,'-c',src,'-o',o],check=True)
 return o
with concurrent.futures.ThreadPoolExecutor(8) as pool: objs=list(pool.map(build,files))
exe=out/'uxplay.exe'
sp.run(['g++','-s','-o',exe,*objs,*['runtime/lib'+x+'.dll' for x in 'gstapp-1.0-0 gstvideo-1.0-0 gstaudio-1.0-0 gstbase-1.0-0 gstreamer-1.0-0 gobject-2.0-0 glib-2.0-0 plist-2.0 crypto-3-x64'.split()],'-lws2_32','-liphlpapi','-lpthread','-lwsock32'],check=True)
# Keep only the DLL dependency closure of the player and selected GStreamer plugins.
deps={p.name.lower():p for p in Path('runtime').glob('*.dll') if p.name.lower()!='dnssd.dll'}
plugins=Path('runtime/lib/gstreamer-1.0')
shutil.copytree(plugins,out/'lib/gstreamer-1.0',dirs_exist_ok=True)
pending=[exe,*plugins.glob('*.dll')]
while pending:
 p=pending.pop()
 data=sp.check_output(['objdump','-p',p]).decode(errors='ignore')
 for item in re.findall(r'DLL Name: (\S+)',data):
  dll=deps.pop(item.lower(),None)
  if dll:
   shutil.copy2(dll,out)
   pending.append(dll)
print(exe)
