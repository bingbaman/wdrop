"""Use a FRESH sibling work directory. Requires Python 3.11+, Git, curl.exe and Windows tar with zstd."""
import hashlib,json,pathlib,subprocess as sp,concurrent.futures
P=pathlib.Path
here=P(__file__).resolve().parent
if any(P(x).exists() for x in ['audio','ux','runtime','ucrt64']):raise SystemExit('Choose a clean build directory')
def fetch(url,sha):
 f=P(url.split('/')[-1])
 if not f.exists():sp.run(['curl.exe','--fail','--location','--retry','2',url,'-o',str(f)],check=True)
 if hashlib.sha256(f.read_bytes()).hexdigest()!=sha:raise ValueError(f'Check source and digest: {f}')
 return f
for repo,dest,commit in [('FDH2/UxPlay','ux','026f9ba0a59d41002958e32f594c50d4be12c687'),('YimingZhanshen/Airplay2OnWindows','audio','8e1e03d35f9e8b3254c4ffc529c2ef78b0995847')]:
 sp.run(['git','init',dest],check=True)
 sp.run(['git','-C',dest,'fetch','--depth','1','https://github.com/'+repo+'.git',commit],check=True)
 sp.run(['git','-C',dest,'checkout','--detach',commit],check=True)
fetch('https://raw.githubusercontent.com/apple-oss-distributions/mDNSResponder/main/mDNSShared/dns_sd.h','5d0ca50f207f6eb02e09d743f9b65d2ade65e8f81862dcd3703845b4fe87a9c1')
a=fetch('https://github.com/YimingZhanshen/Airplay2OnWindows/releases/download/v1.0.0/AirPlay-win-x64.zip','b0ef4db9bc7f5afc5301f87125138d97f2cc62d713d3e6a4f890b2b82d486cb1')
sp.run(['tar','-xf',a,'libfdk-aac-2.dll'],check=True)
b=fetch('https://github.com/leapbtw/uxplay-windows/releases/download/2.0.0.1736/uxplay-windows.zip','9d3a51c15fc9db857351195e7eb7bbb21700d9ae25d936a54bcf8536b62cca18')
P('runtime').mkdir()
sp.run(['tar','-xf',b,'-C','runtime'],check=True)
def install(pair):
 name,sha=pair
 pkg=fetch('https://repo.msys2.org/mingw/ucrt64/'+name,sha)
 sp.run(['tar','-xf',pkg,'ucrt64'],check=True)
with concurrent.futures.ThreadPoolExecutor(5) as pool:list(pool.map(install,json.loads((here/'msys-packages.json').read_text()).values()))
