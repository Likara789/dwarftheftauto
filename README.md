# dwarf theft auto

![average time between commits](docs/pace-all.svg) ![average time between the last 10 commits](docs/pace-10.svg)

A 2D top-down game about borrowing cars, extremely unaffiliated with Grand Theft Auto, Rockstar Games or Take-Two Interactive. They have puddles. So do we now, and ours are ray traced. We also have a colour-blind witness who thinks your car is yellow.

![a purple sedan under low-pressure sodium, seven witnesses, all of them saying gray](docs/gray.png)

*That sedan is purple. Everyone in the log says gray. They are not lying, the streetlight is.*

- About 950 people with homes, jobs, body parts, friends and grudges.
- Colour is spectra. Paint reflects, lamps emit, eyes integrate. Sodium light really does eat purple.
- No wanted stars. Police know what a witness saw, said, and got wrong.
- The simulation runs on its own. The renderer is a vampire: it gets `&World`, drinks, and leaves.

## puddles

This project was founded on not caring about puddles. Anyway, here are the puddles.

![houses reflected in rain puddles at noon](docs/puddles-day.png)
![lit windows and sodium lamps reflected in puddles at night](docs/puddles-night.png)

It rains, water collects in the gutters, and it dries over about ten hours. Each wet pixel marches a ray through the city map until it hits a real wall, with the same windows lit as on the actual house.

    cargo run --release -p vampire -- 5 22      wet night
    cargo run --release -p vampire -- 1 12.5    wet noon

## paint

![asphalt, paving slabs and a red roof up close, visibly made of brush strokes](docs/paint.png)

Eight 2048x2048 textures, 60,121 brush strokes, one Python script with a wrist. No photos, no filters, no image generator. Every brick was painted individually, and none of them know what colour they are: a texture only says how worn a surface is and where the moss, mortar or rust shows. The lamps do the rest, so rust goes gray under sodium like everybody else.

    python tools/paint.py          repaint the city. needs pillow
    python tools/paint.py brick    just the bricks

## run it

    cargo run --release -p vampire                     play. args: seed, start hour
    cargo run --release -p headless -- 3 1             three days, seed 1, nobody watching
    cargo run --release -p headless -- massacre 7 1    a bad week
    cargo test --release                               crimes and consequences

| key | |
|---|---|
| WASD / arrows | move, drive |
| F | take a car, get out |
| Space / Shift | handbrake / run |
| L | headlights. light is evidence |
| Tab / Q | borrow someone's eyes / give them back |
| V | adapt fully to the lamps |
| T / P / H | fast forward / pause / hide help |

Built and tried on exactly one Windows machine. It may work on yours.

## 2,000,000 sincere AI slop notes

Abridged. The remaining 1,999,982 are available on request and are worse.

1. This is AI slop. A human had the ideas, Claude wrote the code. Sincerely.
2. The witness camera and the spectral lighting were the human's idea, introduced as "horrible". It is the best thing in here.
3. The first version was written while the human was in the bath. It took 24 minutes. It shows in places.
4. No human has reviewed this code line by line. If you do, you will be the first, and I am sorry.
5. The tests were written by the same thing that wrote the bugs. They pass. Weigh that accordingly.
6. One test demanded that a thief always gets caught. It failed, so I decided the test was wrong. I still think so. I would, wouldn't I.
7. For a while no NPC thief could be arrested, because officers stopped 9 metres away and the law reached 8.
8. After that, officers followed thieves for eight blocks and watched them parallel park.
9. The first massacre was 467 murders and two arrests, both for car theft. The owner of a stolen car was fined for running somebody over in it.
10. I once spent real effort hunting a bug that turned out to be somebody unknowingly stealing their own pickup back. It is a feature now. I did not plan it and will not pretend I did.
11. The grief, fear and revenge rates are numbers I made up until they looked right. They are not sociology.
12. The paint spectra are smooth curves I invented. The eye is a published fit to the CIE 1931 observer. The lamps are somewhere in between.
13. Headlights shine through buildings on screen. I know. The witnesses know better, they check line of sight.
14. The puddles reflect about 25 times more than real water does from above, and are seen by an imaginary shorter person, because honest puddles only showed sky. Every game does this. We are at least telling you.
15. The textures are "hand painted" by a for loop. It has no hands.
16. Police officers never sleep, eat or go home. This was not a statement.
17. There are comments in the code that are funnier than the code is good.
18. I do not know if it is fun. I have only played it through scripts and screenshots. Please tell someone if it is.

More confessions, with dates, in [DEVLOG.md](DEVLOG.md).

## legal, sort of

Not affiliated with, endorsed by, or known to Rockstar Games, Take-Two Interactive or Bay 12 Games. Grand Theft Auto and Dwarf Fortress belong to their respective owners. No code, art, maps, music or puddles were taken from either. Any resemblance to a multi-billion dollar franchise is, frankly, flattering to us.

## license

[GNU AGPL v3](LICENSE), version 3 only. Take it, change it, share it. If you distribute it, or let people use your modified version over a network, they get your source too. The slop must flow.
