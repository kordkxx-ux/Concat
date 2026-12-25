# Liquid glass

How OverFlow looks, and why, in numbers any platform can take. The phone is
the first to wear it (`android-native/.../ui/glass`, `ui/theme/Theme.kt`);
Windows and Mac follow from this page.

## The rule

Glass is for what floats: bars, docks, panels, sheets, dialogs, round
buttons. What is edited is never made of it: the video, the timeline, clips
and pictures in a library are solid and slide *under* the glass.

- Glass does not lie on glass. A control on a panel is a lighter patch
  (`raised`, `launchField`) with a lit rim, not another lens.
- One thing on a screen is lit in the app's colour: what the screen is for.
- Text always has a tint under it. If a word is hard to read over a white
  clip, the tint is wrong, not the word.

## Page

Night, `#05060F`, with three soft radial lights in the theme's colours.
Places are shares of the page, reach is a share of its longer side.

| Light   | At           | Reach | Strength |
| ------- | ------------ | ----- | -------- |
| first   | 0.96, 0.03   | 0.50  | 46%      |
| third   | -0.02, 0.52  | 0.50  | 30%      |
| second  | 0.92, 1.00   | 0.42  | 28%      |

Each fades from its strength at the middle through 36% of it halfway to
nothing. The default theme: first `#7D4DFF`, second `#C247E8`, third
`#2D7DFF`, accent `#B49BFF`. The others are in `COLOUR_THEMES`.

## Fills

White let through, so they work over any light:

| Name          | White | For                             |
| ------------- | ----- | ------------------------------- |
| `panel`       | 7%    | a card on the page              |
| `launchField` | 8%    | a chip at rest, a search field  |
| `raised`      | 12%   | a quiet button                  |
| `fieldActive` | 18%   | a slider's rail                 |
| `line`        | 12%   | a hairline                      |
| `lineStrong`  | 24%   | a hairline that must be seen    |

`well`, `#02030A` at 36%, is a place pressed in: text fields, lanes. Text is
`#F4F5FF`, `#C3C9E8` when muted, `#949DC8` when dim.

## The material

| | Regular: bars, buttons | Thick: panels, dialogs |
| --- | --- | --- |
| Tint | `#141832` at 46% | `#11152C` at 75% |
| Blur radius | 6 | 20 |
| Saturation | 1.6 | 1.6 |
| Rim depth | 20 | 24 |
| Bend at the edge | 24 | 30 |
| Edge light | 62% white | 62% white |
| Sheen at the top | 10% white | 7% white |
| Shadow lift | 10 | 18 |

Lengths are in dp (logical pixels). Drawn from the bottom up:

1. the shadow;
2. what lies behind, blurred, then made richer by the saturation;
3. the lens: within *rim depth* of the edge the picture is taken from
   further in, along the shape's normal, by up to *bend*, on a quarter
   circle's curve, red a little less and blue a little more;
4. the tint;
5. the sheen: from the top to nothing at 42%, then a third of it at the foot;
6. the content;
7. a 1 dp rim, brightest at the top left, caught again at the bottom right.

The lens is the `LENS` shader in `Glass.kt`: a rounded rectangle's signed
distance, some thirty lines. It has no Android in it.

## Three looks

| Look | When | Steps |
| --- | --- | --- |
| Liquid | Android 13+ | all |
| Frosted | Android 12 | all but the lens |
| Painted | older, little memory, saving power, or asked for in Settings | the page's own lights drawn where the glass is, in place of 2 and 3 |

Painted is not a lesser screen: the page's lights are soft already, so a bar
over the page looks the same. Only what slides under it is not seen. No
layer is kept and nothing is redrawn.

The video is on a surface of its own behind the window and cannot be read
back, so glass over it is always painted.

## Shape, space, motion

- Radii: 6, 10, 14, 20, 26, and 30 for floating glass. Bars and buttons are
  capsules. A thing inside another is rounder by less: outer radius minus
  the gap.
- Floating glass keeps 10 from the screen's sides and from other glass.
  Nothing to press is smaller than 32; bars are 54 to 72 high.
- What moves is on a spring (damping ratio, stiffness): press 0.55, 700;
  the light spot's front edge 0.8, 620 and its back edge 0.9, 300, which
  stretches it on the way; a panel 0.82, 420. A held button gives by 6%, a
  round one by 12%. Colours and fades take 200 ms.

## On Windows and Mac (Slint)

- Tokens are in `src/crates/concat/ui/theme/`: a glass ladder over the page's
  lights and an opaque one for `Theme.solid`, which Settings > Appearance >
  Less transparency turns on, and drawing in software does by itself.
- The page's lights and the light in a piece of glass are in
  `ui/primitives/glass.slint`. Panes are glass without a blur: the lights are
  soft already, and a pane beside the monitor is drawn at every frame of
  playback. What floats over content - menus, dialogs, toasts - is a `sheet`
  with Slint's own `backdrop-blur` (since 1.19).
- A lens needs the window's own renderer: the timeline drawn to a texture,
  and the bar drawn from it as a wgpu pass. It is not made.
- The video there is a texture, so glass over it can be real.
