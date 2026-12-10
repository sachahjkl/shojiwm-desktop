# Desktop gadgets

The CPU Meter and the Clock sit on the main screen's desktop (`desktop/gadgets.rs`). Both move
all the time, so both cost frames all the time. Each draws only as often as what it shows can
change, and not at all while nobody can see it.

## Covered: nothing moves

`dialogs::desktop_covered()` says whether the screen saver or the lock screen covers the desktop.
It is true from the moment the saver's layers are asked for (idle time or Preview) or the lock is
asked for (`Locking`), until they go.

- While covered, the CPU Meter drops its reading handle: the reading thread sleeps when no handle
  wants readings. The dials keep the last value and stop any transition at its end.
- While covered, the Clock stops reading the time, so its hands are not drawn again.
- When the cover goes, the Clock shows the time at once. The Meter keeps its last values until a
  new reading comes, then moves to it as after any reading: nothing jumps.
- The first CPU reading after the handle is made again can be the average since boot (the
  reading thread forgets the last reading when no handle wants readings). A CPU reading that
  comes within the first second of a handle is ignored.

Refused: hiding the gadgets under the saver. The layer and the gadgets' nodes go and come back,
and the meter starts again from nothing.

The compositor does not tell the shell when the screens are off. Then no frame comes, so the
transitions stop by themselves; a reading every 1.5 s on its own thread is all that is left.

## The Meter's dials

A reading comes every 1.5 s. The dial goes to it in 400 ms with OutCubic, as in the QML gadget,
but it is not animated at the display's rate: a 180 Hz screen made 72 frames for each reading.

- The dial moves in steps of 1/30 s, each taken in a frame (a timer, then `request_frame`, as the
  savers' steps). A dial 104 pixels wide shows no difference at a higher rate.
- A change of less than 2 % goes there at once, in one frame: its arc moves by less than two
  pixels, which a transition does not show.

## The Clock

The Clock gadget reads the time once a second (`local_time(Every::Second)`): its seconds hand
moves once a second, so it draws once a second. The taskbar's clock and the lock screen's read it
once a minute.
