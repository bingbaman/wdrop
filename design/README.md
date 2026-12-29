# wdrop artwork and motion sources

All inputs use local demo fixtures. No screen recording or user history is needed. The palette is deep navy `#061325` with ice blue `#80dbff`. The banner is typeset in Fraunces. The film uses the Windows UI fonts. See [credits and licensing](../THIRD_PARTY_NOTICES.md).

## Glass cat

[awake.py](awake.py) and [finalcats.py](finalcats.py) construct the original Blender scenes from geometry and materials. Run each from a new working directory in background mode. The paths below assume the current directory contains the scripts. Frame 1 of the first scene and frame 3 of the second produce the open-eyed cat and sleeping cat, respectively. Rendering depends on Blender version and device. The flat variants are editable SVGs in [cat1.svg](../assets/cat1.svg) and [cat0.svg](../assets/cat0.svg).

```powershell
blender --background --python awake.py -- ./awake 512 80
blender --background --python finalcats.py -- ./sleep 1024 112
ffmpeg -n -i awake/Awake.png -vf scale=256:256:flags=lanczos -c:v png -frames:v 1 cat.ico
```

## Homepage animation

Follow the [15-second cut](fast-cut.md) to rebuild the English and Chinese homepage GIFs or render the MP4s with music. The commands below create the input snapshots.

## Rebuild the two earlier cuts

The 20-second editorial film uses [motion.cjs](motion.cjs). The 22-second motion study uses [Cinetic Studio 3.1](https://github.com/Leonxlnx/cinetic/tree/07e41b240ad41e3831732b2257e491882b6c4ef3/skills/cinetic-studio). Its [cue sheet](cue.py) uses the upstream motion module for distance-based paths, staggered movement, word replacement and mark alignment. Obtain the upstream tools separately. Both early scores are original synthesized stereo cues with no external recordings. All media titles and files are examples. The animated pointers, highlight, phone illustration and paste destination are editorial overlays.

Use Windows x64 with Node 24, FFmpeg with libx264, Python 3.11+ with NumPy, and the [Rust build tools](../docs/build.md). Work in a new sibling of the checkout. Set `CINETIC_SCRIPTS` to the full path of Cinetic Studio's scripts directory. Start at the repository root. The snapshot feature is for testing only.

```powershell
cargo build --release --locked --features snapshots
$exe = (Resolve-Path target/release/wdrop.exe).Path
$work = New-Item -ItemType Directory ../wdrop-art
Copy-Item design/*.cjs,design/cue.py,design/package.json,assets/Awake.png,assets/Doze.png -Destination $work
Set-Location $work
npm install --prefix . --ignore-scripts --no-audit --no-fund
node art.cjs .
node theme.cjs
node theme-b.cjs
python cue.py "$env:CINETIC_SCRIPTS"
foreach ($lang in 'en','zh') {
    foreach ($set in 'final','files') {
        $folder = New-Item -ItemType Directory "$lang-$set"
        $views = if ($set -eq 'files') { @('drop') } else { @('hover','player','drop','clipboard') }
        foreach ($page in $views) {
            $flags = "--preview $page glass --lang $lang --capture"
            if ($set -eq 'files') { $flags += ' --sample-files' }
            $p = Start-Process -FilePath $exe -WorkingDirectory $folder -ArgumentList $flags -WindowStyle Hidden -Wait -PassThru
            if ($p.ExitCode) { throw "Capture failed for $page" }
        }
    }
    node motion.cjs $lang . . render
    node cinetic.cjs $lang . . render
}
node finish.cjs
```

Inspect both final MP4s and their GIFs before updating the repository. Keep captions legible at mobile widths. The GIFs omit audio. Use a fresh render directory for retries.
