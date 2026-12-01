"""Generate a minimal 16x16 + 32x32 ICO for the arh Tauri app (no PIL needed)."""
import struct
import os

OUT = r"C:\Users\nagaraj\Desktop\app\arh\src-tauri\icons\icon.ico"
os.makedirs(os.path.dirname(OUT), exist_ok=True)


def bmp_icon(size):
    # BGRA pixels, bottom-up; terracotta square with dark border (Claude-ish accent)
    accent = (0x57, 0x77, 0xD9, 0xFF)  # BGRA for #D97757
    dark = (0x15, 0x19, 0x1A, 0xFF)    # BGRA for #1A1915
    px = bytearray()
    for y in range(size - 1, -1, -1):
        for x in range(size):
            border = x in (0, size - 1) or y in (0, size - 1)
            px += bytes(dark if border else accent)
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, len(px) + size * 4, 0, 0, 0, 0)
    and_mask = b"\x00" * (size * 4)
    return header + bytes(px) + and_mask


images = [bmp_icon(16), bmp_icon(32)]
out = struct.pack("<HHH", 0, 1, len(images))
offset = 6 + 16 * len(images)
entries = b""
data = b""
for size, img in zip((16, 32), images):
    entries += struct.pack("<BBBBHHII", size, size, 0, 0, 1, 32, len(img), offset)
    data += img
    offset += len(img)
with open(OUT, "wb") as f:
    f.write(out + entries + data)
print("wrote", OUT, os.path.getsize(OUT), "bytes")
