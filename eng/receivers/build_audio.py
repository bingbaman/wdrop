# Local changes dated 2026-12-29. See THIRD_PARTY_NOTICES.md.
"""Apply the local integration to an isolated Airplay2OnWindows checkout."""
from pathlib import Path
import subprocess as sp,re,shutil,os
root=Path('audio/AirPlay')
if 'HUA_OUT' not in os.environ:raise SystemExit('HUA_OUT must be a clean build directory')
def original(f):return sp.check_output(['git','-C','audio','show','HEAD:AirPlay/'+f]).decode('utf-8-sig')
def save(f,s):(root/f).write_text(s,encoding='utf8')
for f in ['Listeners/Bases/BaseTcpListener.cs','Listeners/Bases/BaseUdpListener.cs']:
 s=original(f).replace('IPAddress.Any','Lan.Address')
 if 'Tcp' in f:
  s=s.replace('_listener.Start();','').replace('Task.Run(() => AcceptClientsAsync','_listener.Start();\n            Task.Run(() => AcceptClientsAsync')
  s=s.replace('await OnDataReceivedAsync(request, response, cancellationToken)',r'''if (this is AirTunesListener && Console.IsErrorRedirected && Environment.GetEnvironmentVariable("HUALINK_PLAYER")=="1" &&
                            request.Headers.ContainsKey("DACP-ID") && request.Headers.ContainsKey("Active-Remote")) {
                            var id=request.Headers["DACP-ID"]; var active=request.Headers["Active-Remote"];
                            if(System.Text.RegularExpressions.Regex.IsMatch(id, @"\A[0-9a-fA-F]{1,16}\z") && uint.TryParse(active,out uint n))
                                Console.Error.WriteLine("HUA_REMOTE "+id+" "+n);
                        }
                        await OnDataReceivedAsync(request, response, cancellationToken)''')
  s=s.replace('Console.WriteLine($"Client disconnected: {remoteEndpoint}");','if(this is AirTunesListener)Console.Error.WriteLine("HUA_END");')
 save(f,s)
f='AirPlayReceiver.cs'
s=original(f).replace('using Makaretu.Dns;','').replace('private MulticastService _mdns = null;','private Lan _mdns;')
txt=re.findall(r'airTunes.AddProperty\("([^"]+)", "([^"]+)"\)',s)
assert len(txt)>10
s=s[:s.index('_mdns = new MulticastService')] + '''_mdns = new Lan();
            _mdns.Register(deviceIdInstance + "@" + _instance, _airTunesPort, new[] {
                '''+',\n                '.join('"'+k+'='+v+'"' for k,v in txt)+'''
            });
            Console.Error.WriteLine("HUA_READY");
            return Task.CompletedTask;
        }

        '''+s[s.index('public void OnSetVolume('):]
save(f,s)
save('Lan.cs',r'''using System;
using System.Net;
using System.Text;
using System.Runtime.InteropServices;
using System.Collections.Generic;
namespace AirPlay {
    internal sealed class Lan {
        public static IPAddress Address {
            get {
                var ip = IPAddress.Parse(Environment.GetEnvironmentVariable("HUALINK_IP"));
                if (ip.Equals(IPAddress.Any) || ip.AddressFamily!=System.Net.Sockets.AddressFamily.InterNetwork)
                    throw new InvalidOperationException();
                return ip;
            }
        }
        [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
        [DllImport("dnssd.dll")]
        static extern int DNSServiceRegister(out IntPtr handle, uint flags, uint index,
            [MarshalAs(UnmanagedType.LPUTF8Str)]string name,string type,string domain,string host,
            ushort port,ushort length,byte[] data,IntPtr reply,IntPtr ctx);
        [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
        [DllImport("dnssd.dll")] static extern void DNSServiceRefDeallocate(IntPtr handle);
        IntPtr handle;
        public void Register(string name,ushort port,string[] fields) {
            uint index=uint.Parse(Environment.GetEnvironmentVariable("HUALINK_IF"));
            if(index==0) throw new InvalidOperationException();
            var bytes=new List<byte>();
            foreach(var field in fields) {
                var b=Encoding.UTF8.GetBytes(field);
                bytes.Add(checked((byte)b.Length));bytes.AddRange(b);
            }
            if(Environment.GetEnvironmentVariable("HUALINK_TEST")=="1" && IPAddress.IsLoopback(Address))return;
            var error=DNSServiceRegister(out handle,0,index,name,"_raop._tcp",null,null,
                (ushort)IPAddress.HostToNetworkOrder((short)port),(ushort)bytes.Count,bytes.ToArray(),IntPtr.Zero,IntPtr.Zero);
            if(error!=0) throw new InvalidOperationException("Bonjour "+error);
        }
        public void Stop(){if(handle!=IntPtr.Zero)DNSServiceRefDeallocate(handle);handle=IntPtr.Zero;}
    }
}''')
f='AirPlayService.cs'
s=original(f).replace('Console.WriteLine("Continuing without audio output...");','throw;').replace('_videoOutput = new VideoOutputService();','_videoOutput = null;')
s=s.replace('int pcmReceivedCount = 0;', 'long lastFrame = -1000; int pcmReceivedCount = 0;').replace('_audioOutput?.AddSamples(e.Data, 0, e.Length);','''_audioOutput?.AddSamples(e.Data, 0, e.Length);
                    if (_audioOutput != null && e.Length>0 && Environment.TickCount64-lastFrame>700) {
                        lastFrame=Environment.TickCount64;Console.Error.WriteLine("HUA_AUDIO");
                    }''')
save(f,s)
f='Listeners/AirTunesListener.cs'
s=original(f).replace('"airserver"','Environment.GetEnvironmentVariable("AirPlayReceiver__Instance")').replace('"78:7B:8A:BD:C9:4D"','Environment.GetEnvironmentVariable("AirPlayReceiver__DeviceMacAddress")')
s=s.replace('// DO SOMETHING W/ PROGRESS','Console.Error.WriteLine($"HUA_TIME {start} {current} {end}");')
s=s.replace('contentType.Equals("image/jpeg", StringComparison.OrdinalIgnoreCase)','contentType.Equals("image/jpeg", StringComparison.OrdinalIgnoreCase) || contentType.Equals("image/png",StringComparison.OrdinalIgnoreCase)')
s=s.replace('// DO SOMETHING W/ IMAGE','if(image.Length<=3145728 && Environment.GetEnvironmentVariable("HUALINK_PLAYER")=="1")Console.Error.WriteLine("HUA_ART "+Convert.ToBase64String(image));')
s=s.replace('var output = dmap.Decode(request.Body);','if(request.Body.Length<=131072 && Environment.GetEnvironmentVariable("HUALINK_PLAYER")=="1")Console.Error.WriteLine("HUA_META "+Convert.ToBase64String(request.Body));')
save(f,s)
f='AirPlay.csproj'
save(f,re.sub(r'.*Makaretu.Dns.Multicast.*\n','',original(f)))
out=Path(os.environ['HUA_OUT']).resolve()/'Audio'
out.mkdir(exist_ok=False,parents=True)
sp.run(['dotnet','publish',root,'-c','Release','--no-self-contained','-o',out,'--nologo','-p:NuGetAudit=true',f'-p:PathMap={root.resolve()}=/_/AirPlay','-p:DebugType=None'],check=True)
shutil.copy2('libfdk-aac-2.dll',out)
