# When a Figma capture looks wrong

When you drew by sending scripts to Figma (the plugin API) and the capture shows one of these, suspect the cause in the table before the content you drew. Each one happened.

| The capture shows | Cause | Fix |
|---|---|---|
| An image slot is blank | webp uploads but is not drawn | convert to PNG and place it again |
| A panel or card has a black background | the fallback color of a fill bound to a color variable was left black. One file needed 307 places fixed | set the fallback to the variable's real color too |
| A long list is cut at the screen height | `resize()` puts the vertical sizing back to fixed | set `primaryAxisSizingMode='AUTO'` again after `resize` |
| An icon is squashed | `resize()` does not keep the ratio | use `rescale(target size / current width)` |
| Text overflows instead of wrapping | the wrap settings were given in the wrong order | attach to the auto-layout parent, then `layoutSizingHorizontal='FILL'`, then `textAutoResize='HEIGHT'` |
| A bar or button block that belongs on top is covered | a node added later sits above | after drawing everything, move it to the top layer; count covered ones in the audit |
| Elements of a resized frame are stretched or distorted | `resize` on a cloned frame lets the children's constraints stretch them at will. A logo's aspect ratio went from 1.877 to 1.32 | after resizing, set every element to its target dimensions again. Safer: create an empty frame and assemble it by cloning the master's children one by one; when the ratio changes a lot, as from portrait to landscape, use only this way |
| The content of a shrunk component sticks out or is gone | in a mask instance that holds vectors, `rescale` leaves the inner children at their original size | clone, `detachInstance`, then `rescale`, in that order. A mask holding only a photo can be scaled as it is |
| Text is entirely invisible | in an environment where the font could not be loaded, an override such as per-range color was applied to text inside an instance | hard to undo, so clone again from the master. Without the font, cloning, `rescale` and recoloring text outside an instance work; size, content and alignment of text change only with the font loaded |
| Text slid sideways onto another element | changing `textAutoResize` on centered text re-anchors the box around its center | set x again after the change |
| An element appears twice, or something is half drawn | the call was cut off by a timeout and only part was applied | read the page back, clear duplicates and unfinished items, then continue |

- A call that ends in an error is cancelled as a whole. Only a call cut off by a timeout leaves part behind. In both cases read the canvas to confirm before sending again.
- Do not guess the name of a component property value: print `componentProperties` first. Some values are lowercase strings such as `'true'`.
- Load the fonts inside a frame before cloning it or moving it to another page.
- Loading every page at once times out. Work one page at a time.
