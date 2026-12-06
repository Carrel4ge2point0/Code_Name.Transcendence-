"""Assassin's Creed Mirage : ce que l'add-on doit savoir de ce jeu au-delà du JSON commun."""
import math
import struct

ARMATURE = "Basim"


def lire_hex(hexa):
    """Codec 21 (genoux, coudes, doigts), lecture seule : rotation sur Z local. Même lecture que le moteur."""
    b = bytes.fromhex(hexa)
    t = b[0]
    if not 21 <= t <= 23:
        return None
    n = struct.unpack_from("<I", b, 5)[0]
    j, d = t - 21, 9
    frames = [0]
    if n > 1:
        if j == 0:
            frames += list(b[d:d + n - 1]); d += n - 1
        elif j == 1:
            frames += list(struct.unpack_from("<%dH" % (n - 1), b, d)); d += 2 * (n - 1)
        else:
            L = b[d] & 63; d += 1
            m = int.from_bytes(b[d:d + L], "little"); d += L
            frames = [2 * i for i in range(8 * L) if m >> i & 1]
    if len(frames) != n or d + 2 * n > len(b):
        return None
    cles = []
    for i in range(n):
        v = struct.unpack_from("<H", b, d + 2 * i)[0]
        x = (v & 0x7FFF) * 4.316100603318773e-05 - 0.7071067690849304
        s = math.sqrt(max(0.0, 1 - x * x))
        cles.append({"Frame": frames[i], "LocalRotation": [0.0, 0.0, s, x] if v & 0x8000 else [0.0, 0.0, x, s]})
    return cles
