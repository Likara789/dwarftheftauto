# dwarf theft auto

GTA with Dwarf Fortress brain damage. Rust. The sim runs alone; the renderer (`vampire`) only gets `&World`.

    cargo run --release -p vampire            play (args: seed, start hour)
    cargo run --release -p headless -- 3 1    three days, seed 1, nobody watching
    cargo test --release                      crimes and consequences

## rules
- `sim` knows nothing about windows, GPUs or clocks. Same seed + same input = same city.
- One tick is one game second, 1/20 real second. A day is 72 real minutes.
- Colour is spectra, never RGB. `spectrum.rs` has the paint, lamp and eye curves; everything else is a table lookup.
- No wanted level. Police know what was reported. `law.rs` may only read the truth inside `verdict` and at the scene of a chase.

## 30 dec, first slice (while someone was in the bath)
Start 22:10, finish 22:34.
- District: 36 blocks, 144 lots, ~950 people with homes, jobs, shifts, body parts, grudges, some colour blind.
- Witnesses render a 128-ray 1D retina. Sodium kills hue with no special case: one wavelength, adapted eye, done.
- Reports merge into cases. Cops scan with the same eyes, and stop innocent people in the wrong gray car.
- Sharp officers work out which paints the lamp could have hidden and widen the search.
- NPC thieves steal, stash, and get cars resprayed. Lost car -> late -> fired is wired up through event causes.
- Cops used to stop 9.0m from suspects and need 8.0m to arrest. Zero arrests in history. Fixed.
- Cops used to tailgate thieves until they parallel parked. Now there is a PIT manoeuvre.

## 30 dec, the massacre
`headless massacre [days] [seed]`: a bot with player controls kills half the city, then the rest get a week alone. `headless control` is the same city left in peace.
- First run: 467 murders, 2 arrests, both for car theft. The owner of the car got fined for the bodies.
- Cops ignored every other case once they had a plate. Same plate is one case now, murder is on the charge sheet, and more calls bring more cars. NPC thieves get caught too.
- Greta Bell stole Walt Crowe's pickup, resprayed it, and parked it where it was taken from. Walt drove it home. Now an event.
- The city does not grieve. Businesses run with half their staff, nobody is afraid to go outside. Fix this.

## known lies
- Headlight beams shine through buildings on screen (the sim does check line of sight).
- An officer in a chase recognises the car itself once they have lit it up.
- Officers never sleep, eat or go home. Accurate, but unintentional.
- Getting fired over a stolen car is possible but rare. Mostly people are just late.
- Grudges are recorded and nobody acts on them yet.
- Parked and turning NPC cars pass through each other.

## next
- Grudges that turn into something. That is where the stories are.
- Respray shop for the player, and stealing clothes: witnesses should describe the thief too.
- City council swaps sodium for LED, ruins your street.
- Interiors.
