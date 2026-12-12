# Window placement

The pointer chooses a screen. Split its work area, not the physical pixels.
Round boundaries once so adjacent cells meet even at odd widths. A corner wins
over an edge. A tab drop wins over both. Commit the rectangle shown in the preview.

The drag owns the shake detector. Count sustained horizontal reversals and fire
once on release so cancelling a drag cannot hide unrelated windows. Reuse the
Super+Home restore set. Leave the gesture off until the user enables it.

Use the compositor setting replay for placement. Rebind disabled monitor
shortcuts to VoidSymbol so other applications can use the original keys.
