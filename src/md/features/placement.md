# Window placement

The thumbnail menu selects a window by its foreign toplevel identifier. Titles
can coincide. Store opacity and the topmost flag on the window, not the app.
Topmost windows keep their relative stack order below highlights and fullscreen.
Disabling the controls clears both overrides, including those on hidden tabs.

The pointer chooses a screen. Split its work area, not the physical pixels.
Round boundaries once so adjacent cells meet even at odd widths. A corner wins
over an edge. A tab drop wins over both. Commit the rectangle shown in the preview.

The drag owns the shake detector. Count sustained horizontal reversals and fire
once on release so cancelling a drag cannot hide unrelated windows. Reuse the
Super+Home restore set. Leave the gesture off until the user enables it.

Use the compositor setting replay for placement. Rebind disabled monitor
shortcuts to VoidSymbol so other applications can use the original keys.
