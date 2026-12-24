# The first ten seconds

Picture: `storyboard.png`. Code: `film.js`, a pure function of t. `node look/film/render.mjs video` writes the frames to
`first-ten.mp4` (30 frames a second, rsvg and ffmpeg, no browser). Beat grid 120 a minute, one beat = 15 frames.

| Time | Picture | One move | Sound (-14 LUFS, a hit one frame after its picture) |
|---|---|---|---|
| 0.00 - 1.60 | The cover: "Everybody Paid." on vest, so the first frame is the thumbnail | none, hold | quiet site ambience |
| 1.60 - 1.95 | Night rises over the cover, the chain stands empty | the wipe, ease-out cubic | low rise |
| 1.90 - 2.20 | "The client pays once." | two lines lift 40 px | |
| 2.20 - 2.40 | The client's button is pressed | scale 0.96 and back | click at frame 67 |
| 2.40 - 3.30 | Money runs from the client into three streams of different width | cubic-bezier(.65, 0, .25, 1), 27 frames | rising tone |
| 3.30 | **All three land on the same frame** | spring, damping ratio 0.55 | one hit at frame 100, not three |
| 3.35 - 3.90 | "Everybody, in the same second." | lift | |
| 3.90 - 4.40 | The kept slices drop into the holdback account | same curve, 15 frames | one soft lock at frame 133 |
| 4.40 - 6.00 | Hold | none | |
| 6.00 - 8.40 | "All three see it arrive." Three notifications on one frame at 6.40 | spring from 90 px below | three phones, one hit at frame 193 |
| 8.40 - 10.00 | Vest again: "One transaction. Anyone can check it." Wordmark, "test network" | lift | tail |

Before the video is final: replace 6.00 - 8.40 with a recording of three real phones and 8.40 - 10.00 with the real
proof page (both exist only after the four-level payment is played). A notification on a real phone has not been tried;
if it does not ring, the line stays "All three see it arrive" and shows open screens. No amount on screen that did not
come from that recorded payment. No AI voice, no stock picture.
