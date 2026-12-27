# Статус порта VoidEye 0.2.0-alpha.1

Windows v0.1.1 не изменён: SHA256 76831491EA5E0D898AF7C145F6BF79841AB27EC1BE2517EC258B71FDD78F9508.

## Реальная проверка
- Windows: shared core 45/45, portable app 13 тестов, 1 opt-in GPU preview отдельно PASS; RTX 3050 Ti / Vulkan 30/30. Все 2880 кадров контрольных трасс ядра совпали с нативной v0.1.1.
- DirectX 11 ↔ RTX Vulkan: 30/30, max RGB MAE 3.23/255, min silhouette IoU 96.384%. Не упрощали HLSL effects or b2 particles.
- Debian 13.7 x64: 46 core + 14 app + 1 opt-in GUI test = 61/61, all 30 Vulkan software readbacks. llvmpipe 2 cores, 6.566 s/226144 KiB peak RSS for offscreen smoke (not FPS).
- QEMU TCG, 2 vCPU / 2 GiB, Xvfb/Openbox 640×360: real rendered wallpaper, foreground click-through proven, mouse click on desktop accepted, input focus not stolen, unsafe X11/no-EWMH and simulated Wayland refused; normal shutdown restores original framebuffer and client stack.
- Mac: native AppKit implementation and packaging workflow ready, Naga validated and generated Metal shading language for all 10 entries. Native Mac build, Metal rendering and Finder/Spaces behavior NOT RUN until actual ARM64/Intel runner or friend tests.
- Important: X11/Openbox only proven, not all Linux shells. Wayland wallpaper fail-closed; pressure-free preview, power/gaming detection, tray/autostart, arbitrary local HLSL packs are not full Windows parity. GLIBC 2.39+ required by Debian build. Real GPU performance and physical hotplug not measured.

The final Linux artifact SHA256 24ad8ed8a0e28aaed7dcefdeca6c4df70f87773f0c216b4bc48db1e5dbca6139, 5,988,382 bytes. Tested code snapshot SHA256 ebeb8543de3e0cebdd713b0be2cb26959c7521c90477ae55ecbb7e33ea6ee4ac. Later files are documentation only unless explicitly stated.
