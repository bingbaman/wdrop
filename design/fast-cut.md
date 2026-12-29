# wdrop · 15-second cut

## Music credit

[EDM Detection Mode](https://www.incompetech.com/music/royalty-free/index.html?Search=Search&isrc=USUAN1500026) by Kevin MacLeod (incompetech.com), licensed under [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/).

The English and Chinese MP4s use a 15-second excerpt from 00:13.150 through 00:28.150. The edit adds short fades, converts the audio to 48 kHz stereo, reduces the level by 1.7 dB and synchronizes it to the animation. Keep this credit when sharing the videos. The GIFs are silent.

## Timing

At 128 BPM the film lasts eight bars in 4/4. The first downbeat with bass brings in AirPlay. The player opens, the files arrive and the clipboard confirms the copy on the first beat of each feature’s second bar.

| Start | Shot | Action |
| --- | --- | --- |
| 0.000 s | Opening | The sleeping cat and the headline appear. |
| 1.875 s | AirPlay | The player opens at 3.750 s. |
| 5.625 s | AirDrop | The file list fills at 7.500 s. |
| 9.375 s | Clipboard | The selected item gets a check at 11.250 s. |
| 13.125 s | Closing | The cat wakes above the wdrop wordmark. |

## Render

Use [the setup and snapshot commands](README.md) to create the two language folders, the file samples and the cat images in a clean working directory. The fast cut uses [fast.cjs](fast.cjs) and skips the earlier films, their scores and the Cinetic cue sheet. A GIF needs no music file.

```powershell
foreach ($lang in 'en','zh') {
    node fast.cjs $lang . . proof
    node fast.cjs $lang . . gif
}
```

For the MP4, obtain the track separately from the linked artist page and save it in that directory as `EDM Detection Mode.mp3`. The repository excludes the recording. FFmpeg writes the audio credit to the MP4 metadata. The video also carries an end credit.

```powershell
ffmpeg -v error -ss 13.15 -t 15 -i "EDM Detection Mode.mp3" -af "afade=t=in:d=0.016,afade=t=out:st=14.30:d=0.68,aresample=48000" -ar 48000 -ac 2 -c:a pcm_s24le -n selected.wav
foreach ($lang in 'en','zh') {
    node fast.cjs $lang . . render
}
```
