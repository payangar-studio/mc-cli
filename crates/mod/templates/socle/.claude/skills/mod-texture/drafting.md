# Drafting a small texture

For textures up to 32x32. The method and the text format are adapted from
the small-sprite part of [junyudev/pixel-art](https://github.com/junyudev/pixel-art)
by Jun Yu, under the MIT licence: see `LICENSE-pixel-art.txt` beside this
file.

## The format

A palette, a `---` line, then one character per pixel:

```
# anything after a # at the start of a line is a comment
o = #2a1d2e  outline (dark plum, not black)
R = #f0645c  ruby light
r = #c2304a  ruby
d = #7a1f3d  ruby shadow
---
................
.....oooooo.....
....oRRrrrdo....
...oRRrrrrddo...
...oRrrrrrddo...
....orrrrddo....
.....orrddo.....
......oddo......
.......oo.......
```

- A key is one character of your choice, other than `.` and `#`. Pick keys
  that remind you of the material. `.` is a transparent pixel.
- Every row has the same number of characters, and there are as many rows as
  the texture is high (the example above is cut short).
- Each pixel is opaque or fully transparent: no blur, no soft shadow, no
  anti-aliasing.

## Study before drawing

Look at two or three vanilla textures of the same kind, as text and as an
image, and take from them:

- how many colors a material uses, how far apart they are, and whether the
  shadows shift in hue rather than only darken;
- where the light comes from (top left for items);
- the outline: an item has a dark tinted one, a full block has none around
  it, but a shape set into a block may need a dark edge to stand out;
- for a variant of a vanilla block (an ore, a wood), the ground: copy its
  rows from the text and draw over them. The draft is the whole image,
  ground included, not only what you add.

Take the style, not the image: a recolored vanilla texture is not a draft.

## Draw, look, fix

1. Write the whole sprite as text.
2. Look at the enlarged image. Judge the bottom row first, since that is
   how small the game shows it: the texture at its size then twice it, each
   on light and on dark, then its silhouette if it has transparent pixels.
   Does it read at once? Then use the large one to find the pixels to change.
3. For a block, look at the 3x3 tiling at the right: no visible seam, no
   spot or line that repeats and draws the eye. A few big shapes always
   repeat: vary their size and spacing.
4. Check that all the person asked for is there, that the light is
   consistent, and that a lone pixel is there on purpose (a glint), not
   noise.
5. Fix and look again. Two or three rounds are usually enough.
