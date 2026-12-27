# widbar-smooth

A small helper for this fork, not part of the original Smooth. It

- gives [WidBar](https://github.com/andelby/widbar) a place to live, in the gap that this fork leaves left of the clock,
- moves EarTrumpet's panel and menu above the icon that was clicked,
- shows the desktop on a click into the bottom right corner, or when something dragged is held there for a moment.

It knows one primary monitor with the bar at the bottom.

```
rustc -O -C target-feature=+crt-static widbar-smooth.rs
```

Start it together with Smooth. In WidBar's `settings\config.json` the widget needs `MonitorIndex` 1 and `TaskbarDragEnabled` false.
`AnchorOffsetPx` has to be a place on the right half of the screen, where WidBar finds room; the helper moves the widget from there
(2385 on a screen 2560 pixels wide).
