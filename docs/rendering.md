# GlassDock rendering notes (Agent 03A, Part 1)

This document describes **exactly** what GlassDock draws for the Liquid Glass surface, where the
numbers come from, and - just as importantly - what it does *not* do. It is deliberately blunt
about blur.

## 1. Where the pixels come from

```
settings.json  ──►  Config::appearance.glass : appearance::GlassConfig        (user intent)
                                    │
                                    ├─ resolve(system_dark)  ──►  appearance::GlassResolved
                                    │        (the ONLY place settings become render values;
                                    │         performance mode + blur/animation quality are
                                    │         applied here, not in the view)
                                    ▼
   ui::glass::glass_panel(id, &GlassResolved, border_override, children)
             │                                   ▲
             ├── used by ui/root.rs  (the real dock panel)
             └── used by ui/settings_view.rs (the Live Preview card)
```

There is **one glass renderer** (`ui/glass.rs::glass_panel`) and **one resolver**
(`appearance.rs::GlassConfig::resolve`). The settings window's preview calls the same function with
the same resolved value as the dock, which is why the preview cannot drift from the dock.

Anything that must not be a "magic number" lives in `GlassConfig`, not in the view:

| Render property | Config field | Clamped to |
|---|---|---|
| Panel corner radius | `corner_radius` | `0 .. 64` logical px |
| Border thickness | `border_thickness` | `0 .. 4` logical px |
| Border colour | `border_opacity` × white (mode-tinted) | `0 .. 1` |
| Fill top / bottom | `glass_color`, `tint`, `opacity`, `saturation`, `brightness`, `mode` | opacity `0.20 .. 1.0`, saturation `0 .. 2`, brightness `0.5 .. 1.5` |
| Frost layer count | `blur`, `blur_quality`, `performance`, `visual_effects` | `0 .. 3` |
| Shadow | `shadow_intensity`, `shadow_softness`, `performance` | intensity `0 .. 1`, softness `0 .. 64` px (mode-capped) |
| Highlight | `highlight`, `border_thickness`, `performance`, `visual_effects` | `0 .. 1` |
| Reflection | `reflection`, `performance`, `visual_effects` | `0 .. 1` |

`shadow_blur` is capped at 12 px (Performance), 28 px (Balanced) and 64 px (Quality); the window
reserves `SHADOW_MARGIN = 14` logical px around the panel in `dock::layout`, so the configured
shadow is clipped only if the user asks for a softness above 14 px *and* the margin happens to be
smaller than the blur - the shadow is drawn inside the panel's own box instead of growing the
window. This is a documented compromise, not a bug: growing the window with the shadow would
enlarge the click-through-less input area.

## 2. The render stack (bottom to top)

1. **Window**: GPUI `WindowBackgroundAppearance::Transparent` → per-pixel-alpha swap chain via
   DirectComposition. The area outside the rounded panel is genuinely transparent.
2. **Drop shadow** (if `shadow_enabled`): one `BoxShadow`, `offset = (0, 0.22 × shadow_blur)`,
   `blur = shadow_blur`, `spread = 0`, colour `black @ shadow_intensity × {0.55 dark, 0.35 light}`.
3. **Glass fill**: vertical linear gradient `fill_top → fill_bottom`, where
   `fill_top = adjust(glass_color, saturation, brightness) @ opacity` (dark mode darkens by 10 %,
   light mode lightens by 18 %) and `fill_bottom = adjust(tint, …) @ opacity × 0.94`.
4. **Frost layers** (`0..=3`): nested rounded rectangles inset by `1.5 px` per layer, filled with a
   very soft translucent white (3-7.5 % in dark, 6-13 % in light, scaled by the effective blur).
5. **Inner edge highlight** (if `highlight_enabled`): a 1 px (or `border_thickness`) ring in
   `white @ highlight × {0.32 dark, 0.50 light}`, drawn inside the panel.
6. **Top reflection** (if `reflection_enabled`): a gradient over the top `max(corner_radius, 16)`
   logical px, `white @ reflection × {0.16 dark, 0.26 light}` fading to `alpha = 0`.
7. **Children**: drag grip, application tiles, the `+` and `≡` action tiles, the drop insertion
   marker - all positioned from `DockLayout` (window coordinates minus the panel origin).

Everything after step 1 is drawn and composited by GPUI's Direct3D 11 renderer; GlassDock adds no
renderer, no shader and no graphics dependency.

## 3. Blur: what "blur" means here (honest)

**GlassDock does not sample the desktop behind the dock.** There is no live backdrop blur.

* `DwmSetWindowAttribute` is **not** called (no `DWMWA_SYSTEMBACKDROP_TYPE`, no Mica, no Acrylic).
* `SetWindowCompositionAttribute` blur-behind is **not** called.
* No `Windows.UI.Composition` backdrop brush is used.
* `NATIVE_BLUR_CALLS` in `platform/windows/backdrop.rs` is `0` and `BACKDROP_MODE` reads
  *"Per-pixel-alpha window (DirectComposition) + simulated frost; no live backdrop blur"*.

Why: a DWM backdrop is a **rectangular** effect applied to the whole window. The dock's panel is a
rounded rectangle with a 14 px transparent shadow margin, so a system backdrop would blur the
rectangular corners and the margin too - square blurred corners behind a rounded panel. Layering a
system backdrop under a translucent fill would therefore look *worse* than the simulated frost.

What "Blur (frost)" in the settings window does: it controls how many soft translucent white layers
are stacked on top of the translucent fill (`blur_quality` = 1/2/3 layers, scaled by
`blur_quality × blur` and capped by the performance mode). The frost makes the surface *read* as
glass over a busy wallpaper without any backdrop sampling.

If Agent 03B adds a real backdrop, it must be documented as a genuine blur, and the rounded-corner
interaction has to be solved first (for example by applying `DWMWA_WINDOW_CORNER_PREFERENCE` to a
non-transparent window).

## 4. Window backdrop integration actually used

| Integration | Used? | Where |
|---|---|---|
| GPUI `WindowBackgroundAppearance::Transparent` (DirectComposition per-pixel alpha) | **Yes** | `dock/window.rs::dock_window_options` |
| `WindowKind::PopUp` (`WS_EX_TOOLWINDOW \| WS_EX_TOPMOST`, no frame) | **Yes** | `dock/window.rs` |
| `DwmSetWindowAttribute` (Mica / Acrylic / system backdrop) | No | - |
| `SetWindowCompositionAttribute` (blur behind) | No | - |
| DirectComposition backdrop brush | No | - |

## 5. Capability probing: what is actually probed

One thing, and one thing only: `platform::windows::theme::system_prefers_dark()` reads the
registry value `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`
to resolve `AppearanceMode::Auto`. It is read at start-up and when appearance settings change - no
polling, no watcher.

**No GPU, driver, DirectComposition, Direct3D feature or blur capability is probed.** GlassDock
therefore never claims to detect whether blur is "supported".

## 6. Performance modes (what actually changes)

`PerformanceMode` is resolved into `appearance::PerformanceProfile` inside
`GlassConfig::resolve`, so the view cannot ignore it:

| | Performance | Balanced | Quality |
|---|---|---|---|
| Frost layers (cap) | 0 (no frost) | 1 | 3 |
| `blur_gain` (scales `blur`) | 0.0 | 0.6 | 1.0 |
| Reflection | off | on | on |
| Highlight | on | on | on |
| Shadow | on, softness ≤ 12 px | on, ≤ 28 px | on, ≤ 64 px |
| `animation_scale` | 0.6 | 1.0 | 1.0 |

`visual_effects = false` (settings: *Visual effects*) turns off frost, reflection, highlight and
shadow in one step while keeping the translucent fill.

Animation cost is also shaped by `AnimationQuality`: `Reduced` multiplies durations by 0.6 and the
intensity by 0.7; `Normal`/`Full` are 1.0. The effective duration is
`duration_ms × quality.duration_scale × performance.animation_scale`.

## 7. What is rendered per frame vs. per configuration change

* Configuration changes re-run `resolve` (trivial arithmetic) and produce a new element tree; GPUI
  repaints. No restart, no reload, no flicker: the dock and the preview are the same element, drawn
  in the same frame from the same struct, so there is no intermediate state in which one has the
  new value and the other has the old one.
* The dock requests animation frames **only** while an animation channel is active. With
  animations disabled, or once the reveal fade has finished, `end_frame()` returns `false`, no
  `on_next_frame` callback is registered and the dock is completely idle
  (`ui/animation_host.rs`). See HANDOFF.md section 2 for the frame contract.

## 8. Accessibility notes (Part 1 portion)

* `opacity` is clamped to `>= 0.20`, and the resolver keeps the fill alpha at that floor under every
  preset and performance mode (unit-tested: `readable_contrast_under_every_preset`).
* Minimal icon chrome: tiles draw over the glass with a `white @ 0.15` hover wash and a `1 px`
  white border on fallback tiles, so icon silhouettes stay visible on Clear Glass too.
* Animations can be switched off completely (`AnimationConfig::enabled`); the driver then settles
  every channel immediately and never schedules a frame.
* The settings window uses fixed text sizes with padded rows and 22-40 px hit targets, so it stays
  usable at 100 / 125 / 150 / 200 % DPI scaling.
