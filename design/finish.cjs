// The compiler uses Rec.709 coefficients. Tag the bitstream and MP4 consistently.
const cp = require('node:child_process');
function run(args) {
    const p=cp.spawnSync('ffmpeg',['-v','error','-n',...args],{stdio:'inherit',windowsHide:true});
    if(p.status!==0) throw Error('FFmpeg failed');
}
for(const lang of ['en','zh']){
  const movie='wdrop-B-'+lang+'.mp4';
  run(['-i','wdrop-cinetic-'+lang+'.mp4','-map','0','-c','copy','-bsf:v','h264_metadata=sample_aspect_ratio=1/1:colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0','-aspect:v','16:9','-color_primaries','bt709','-color_trc','bt709','-colorspace','bt709','-movflags','+faststart+write_colr',movie]);
  run(['-i',movie,'-filter_complex','[0:v]fps=14,scale=896:-2:flags=lanczos,split[a][b];[a]palettegen=stats_mode=full:max_colors=224[p];[b][p]paletteuse=dither=none:diff_mode=rectangle','-loop','0','wdrop-B-'+lang+'.gif']);
  run(['-i','wdrop-'+lang+'.mp4','-filter_complex','[0:v]trim=start=1.78:end=19.5,setpts=PTS-STARTPTS,fps=12,scale=832:-2:flags=lanczos,split[a][b];[a]palettegen=stats_mode=full:max_colors=200[p];[b][p]paletteuse=dither=none:diff_mode=rectangle','-loop','0','wdrop-A-'+lang+'.gif']);
}
