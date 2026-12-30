#!/usr/bin/env python3
"""Generate multi-size Airy Translucent Fluent Glass LumaWin.ico (16..256 px)."""

import math
import os
import struct
import zlib

SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def clamp(v: float, lo: float = 0.0, hi: float = 1.0) -> float:
    return lo if v < lo else (hi if v > hi else v)


def smoothstep(edge0: float, edge1: float, x: float) -> float:
    t = clamp((x - edge0) / (edge1 - edge0))
    return t * t * (3.0 - 2.0 * t)


def sd_rounded_box(px: float, py: float, bx: float, by: float, r: float) -> float:
    qx = abs(px) - bx + r
    qy = abs(py) - by + r
    return math.hypot(max(qx, 0.0), max(qy, 0.0)) + min(max(qx, qy), 0.0) - r


def blend(dst: tuple[float, float, float, float], src: tuple[float, float, float, float]) -> tuple[float, float, float, float]:
    sr, sg, sb, sa = src
    dr, dg, db, da = dst
    out_a = sa + da * (1.0 - sa)
    if out_a <= 1e-6:
        return (0.0, 0.0, 0.0, 0.0)
    out_r = (sr * sa + dr * da * (1.0 - sa)) / out_a
    out_g = (sg * sa + dg * da * (1.0 - sa)) / out_a
    out_b = (sb * sa + db * da * (1.0 - sa)) / out_a
    return (out_r, out_g, out_b, out_a)


def sample_pixel(u: float, v: float, size: int) -> tuple[float, float, float, float]:
    """Sample LumaWin Airy Translucent Fluent Glass icon at normalized coords u,v in [-1, 1]."""
    px_step = 2.0 / size

    # 1. Soft rounded Fluent 2 tile (airy translucent sky -> azure -> indigo gradient)
    tile_half = 0.86 if size >= 24 else 0.90
    tile_rad = 0.34 if size >= 24 else 0.32
    d_tile = sd_rounded_box(u, v, tile_half, tile_half, tile_rad)
    tile_cov = 1.0 - smoothstep(-px_step * 0.75, px_step * 0.75, d_tile)

    col = (0.0, 0.0, 0.0, 0.0)
    if tile_cov > 0.0:
        # Luminous diagonal sky-cyan to deep-azure gradient
        t_diag = clamp((u * 0.45 + v * 0.55 + 1.0) * 0.5)
        # Top-left airy luminous cyan (#5CC8FF) -> mid sky (#3898FF) -> bottom-right indigo (#5468FF)
        if t_diag < 0.5:
            k = t_diag * 2.0
            r = 0.36 + (0.22 - 0.36) * k
            g = 0.80 + (0.60 - 0.80) * k
            b = 1.00
        else:
            k = (t_diag - 0.5) * 2.0
            r = 0.22 + (0.34 - 0.22) * k
            g = 0.60 + (0.40 - 0.60) * k
            b = 1.00 + (0.98 - 1.00) * k

        # Subtle airy inner radiance near top-left
        glow = math.exp(-((u + 0.32) ** 2 + (v + 0.38) ** 2) * 1.45) * 0.24
        r = clamp(r + glow)
        g = clamp(g + glow)
        b = clamp(b + glow * 0.8)

        # Slightly translucent glass tile feel (0.94 alpha so it sits airily on taskbar)
        col = blend(col, (r, g, b, tile_cov * 0.94))

        # Crisp top-edge Fluent specular bevel (1px luminous rim)
        rim_width = max(px_step * 1.35, 0.032)
        rim_mask = (1.0 - smoothstep(-px_step, px_step, abs(d_tile + rim_width * 0.5) - rim_width * 0.5)) * tile_cov
        top_light = clamp(0.65 - v * 0.55 - u * 0.20, 0.14, 0.95)
        col = blend(col, (1.0, 1.0, 1.0, rim_mask * top_light * 0.62))

    # 2. Outer airy translucent glass ring (representing display light & halo)
    dist = math.hypot(u, v)
    ring_r = 0.50
    ring_half_w = 0.085 if size >= 24 else 0.105
    d_ring = abs(dist - ring_r) - ring_half_w
    ring_cov = 1.0 - smoothstep(-px_step * 0.75, px_step * 0.75, d_ring)
    if ring_cov > 0.0:
        # High-translucency frosted glass ring (specular brighter at top)
        ring_spec = clamp(0.76 - v * 0.28 - u * 0.12, 0.45, 0.96)
        col = blend(col, (1.0, 1.0, 1.0, ring_cov * ring_spec * 0.58))
        # Fine outer specular stroke
        ring_edge = 1.0 - smoothstep(0.0, px_step * 1.2, abs(d_ring))
        col = blend(col, (1.0, 1.0, 1.0, ring_edge * clamp(0.8 - v * 0.5) * 0.45))

    # 3. Inner crystalline glass sun/aperture core (half-luminous, half-crystal refraction)
    core_r = 0.25 if size >= 24 else 0.27
    d_core = dist - core_r
    core_cov = 1.0 - smoothstep(-px_step * 0.75, px_step * 0.75, d_core)
    if core_cov > 0.0:
        # Slight split luminescence (brighter upper-left crescent for glass depth)
        crescent = smoothstep(-0.22, 0.22, -u * 0.65 - v * 0.75)
        core_alpha = (0.78 + 0.18 * crescent) * core_cov
        col = blend(col, (0.98, 0.99, 1.0, core_alpha))

    # 4. Subtle glass highlight dot at upper-left (lens glint, only for >= 24px)
    if size >= 24:
        d_glint = math.hypot(u + 0.34, v + 0.34) - 0.075
        glint_cov = 1.0 - smoothstep(-px_step, px_step, d_glint)
        if glint_cov > 0.0:
            col = blend(col, (1.0, 1.0, 1.0, glint_cov * 0.68))

    return col


def encode_png(width: int, height: int, rgba: bytes) -> bytes:
    def chunk(ctype: bytes, data: bytes) -> bytes:
        c = ctype + data
        return struct.pack(">I", len(data)) + c + struct.pack(">I", zlib.crc32(c) & 0xFFFFFFFF)

    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )


def render_png(size: int) -> bytes:
    ss = 3 if size <= 48 else 2
    buf = bytearray(size * size * 4)
    idx = 0
    inv_ss = 1.0 / (ss * ss)
    for y in range(size):
        for x in range(size):
            ar = ag = ab = aa = 0.0
            for sy in range(ss):
                for sx in range(ss):
                    u = ((x + (sx + 0.5) / ss) / size) * 2.0 - 1.0
                    v = ((y + (sy + 0.5) / ss) / size) * 2.0 - 1.0
                    r, g, b, a = sample_pixel(u, v, size)
                    ar += r * a
                    ag += g * a
                    ab += b * a
                    aa += a
            aa *= inv_ss
            if aa > 1e-6:
                r = clamp(ar * inv_ss / aa)
                g = clamp(ag * inv_ss / aa)
                b = clamp(ab * inv_ss / aa)
            else:
                r = g = b = 0.0
            buf[idx] = int(round(r * 255.0))
            buf[idx + 1] = int(round(g * 255.0))
            buf[idx + 2] = int(round(b * 255.0))
            buf[idx + 3] = int(round(clamp(aa) * 255.0))
            idx += 4
    return encode_png(size, size, bytes(buf))


def write_ico(path: str, images: list[tuple[int, bytes]]) -> None:
    count = len(images)
    header = struct.pack("<HHH", 0, 1, count)
    offset = 6 + 16 * count
    entries = bytearray()
    payload = bytearray()
    for size, png in images:
        dim = 0 if size >= 256 else size
        entries.extend(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(png), offset))
        payload.extend(png)
        offset += len(png)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(header)
        f.write(entries)
        f.write(payload)


def main() -> None:
    out_dir = os.path.join(os.path.dirname(__file__), "..", "assets")
    images = [(s, render_png(s)) for s in SIZES]
    ico_path = os.path.join(out_dir, "LumaWin.ico")
    write_ico(ico_path, images)
    # Also save 256px preview PNG
    with open(os.path.join(out_dir, "LumaWin-256.png"), "wb") as f:
        f.write(images[-1][1])
    print(f"Generated {ico_path} ({os.path.getsize(ico_path)} bytes, sizes={SIZES})")


if __name__ == "__main__":
    main()
