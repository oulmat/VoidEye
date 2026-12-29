# Eye Packs

VoidEye distinguishes the eye's shader from the appearance settings. Use the editor to change color, motion or material. Write an eye pack for a new shape or custom rendering behavior.

## Create a local eye
1. Locate the portable application directory, the folder containing VoidEye.exe.
2. Copy the included eyes/vesper folder to eyes/my-eye. If starting from source, copy eye-pack-examples/vesper instead.
3. Edit manifest.json and eye.hlsl. Save the shader as UTF-8.
4. In VoidEye settings, use Profiles to reload local packs and choose your design. The app preserves the last working shader if reload fails.

Example manifest:

    {"version":1,"name":"My Eye","shader":"eye.hlsl","material_abi":2}

The directory ID should use 1–64 ASCII letters, digits, hyphens or underscores. The IDs lacuna, noctiluca and rubric are reserved for built-in designs. The manifest is limited to 4 KiB and the shader to 256 KiB. Only one local .hlsl file; no includes, external textures, DLLs or network requests. Load only trusted shaders: expensive GPU loops can stall rendering. Change the folder name while the app is closed if a pack cannot be loaded safely.

## Shader interface
Direct3D 11, Shader Model 5.0, single fullscreen triangle. Use the functions VSMain(uint id : SV_VertexID) : SV_Position and PSMain(float4 pos : SV_Position) : SV_Target. A pack that supports the standard material editor declares material_abi:2 and implements both uniform blocks. Legacy material ABI 1 uses b0 only.

    cbuffer Frame : register(b0) {
        float4 screen, eye, motion, clock, color, effects, shape;
    };
    cbuffer LookParams : register(b1) {
        float4 material0, material1, material2, material3, geometry;
    };

Do not change the order or size of the uniform vectors. b0 is 112 bytes; b1 is 80 bytes.

| Frame | x | y | z | w |
| --- | --- | --- | --- | --- |
| screen | width in pixels | height | inverse width | inverse height |
| eye | center X | center Y | size | openness |
| motion | gaze X | gaze Y | pupil size | cursor response |
| clock | time in seconds | glitch impulse | sleep | quality |
| color | red | green | blue | glow |
| effects | noise | density | glitch strength | preset index |
| shape | circle-to-slit blend | deformation | cursor enabled | click stress |

| Look | x | y | z | w |
| --- | --- | --- | --- | --- |
| material0 | base mode | accent mode | cell scale | density |
| material1 | stroke | angle (rad) | contrast | mix |
| material2 | tint R | tint G | tint B | tint mix |
| material3 | animation | surface lock | region bitmask | palette/phase (style-specific) |
| geometry | depth | yaw limit (rad) | pitch limit (rad) | idle intensity |

Modes: 0 native, 1 ASCII, 2 Braille, 3 dots, 4 stripes, 5 hatch, 6 pixels, 7 halftone, 8 contour, 9 scanlines. Region masks: iris=1, sclera=2, lids=4, pupil rim=8, highlight=16. The values combine by bitwise OR. Zero base mode or zero mix preserves the author material.

Use physical pixel coordinates. Normalize eye-local positions with scale = max(2, min(screen.x, screen.y) * eye.z). Clip to the lid and the configured eye bounds; make the outer area exact black (0,0,0,1). Keep the standard conservative scissor bounds within +/- (0.66, 0.44) * scale. The built-in classic shader has additional internal particle data; local packs should not depend on it.

Keep corneal highlights and iris projection independent from the lid, avoid hard color clipping, and check extreme gaze, blink, click stress, idle, sleep and small scales. Test in preview before attaching to the desktop.

## Source changes
For classic built-in designs, edit the appropriate source in shaders/parts/ and run python scripts/assemble-shaders.py to regenerate the standalone shaders/eye.hlsl. See [shader layout](shader-layout.md). Lacuna, Noctiluca and Rubric have individual HLSL in eye-pack-examples. The Windows build embeds these three and stages only Vesper in dist/eyes, just like the release ZIP. Old eyes/lacuna, eyes/noctiluca and eyes/rubric folders are left untouched but ignored. To keep edits from an old folder, copy it to a new ID (for example eyes/my-rubric), give it a distinct manifest name and reload local packs in Profiles. Changes to built-in shaders require rebuilding; local packs can reload without rebuilding the EXE. Keep a version-controlled backup before modifying your design.
