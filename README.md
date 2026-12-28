# tmbr

Plays one or more pitches, each with its harmonic overtone series.

    cargo install --path .
    tmbr                                        # A440 with 8 overtones
    tmbr -p 220,277.18,329.63 -o 12 -d 4        # A major chord
    tmbr -p 440 --rolloff 2                     # overtones fade faster
    tmbr -p 220 --harmonics odd                 # hollow, clarinet-like
    tmbr --config chord.toml --volume 0.5       # options override the file

Config file (every key is optional):

```toml
pitches = [220, 277.18, 329.63]  # Hz, all played at once
overtones = 12                   # per pitch
volume = 0.3                     # 0.0 to 1.0
duration = 4                     # seconds
rolloff = 1                      # harmonic n has amplitude 1/n^rolloff
harmonics = "all"                # all, odd or even; the fundamental always plays
```
