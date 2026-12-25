from pathlib import Path
import struct
import zlib

icons = Path(__file__).resolve().parents[1] / "src-tauri" / "icons"
sizes = (32, 128, 256)
images = []

for size in sizes:
    image = (icons / f"{size}x{size}.png").read_bytes()
    if image[:8] != b"\x89PNG\r\n\x1a\n" or image[12:16] != b"IHDR":
        raise ValueError(f"Invalid source PNG: {size}")
    width, height, depth, colour = struct.unpack_from(">IIBB", image, 16)
    if (width, height) != (size, size) or depth != 8 or colour not in (2, 6):
        raise ValueError(f"Unexpected source PNG format: {size}")
    offset = 8
    while offset < len(image):
        length = struct.unpack_from(">I", image, offset)[0]
        chunk = image[offset + 4:offset + 8 + length]
        checksum = struct.unpack_from(">I", image, offset + 8 + length)[0]
        if zlib.crc32(chunk) != checksum:
            raise ValueError(f"Corrupt PNG chunk: {size}")
        offset += length + 12
    if offset != len(image):
        raise ValueError(f"Truncated PNG: {size}")
    images.append((size, image))

header = struct.pack("<HHH", 0, 1, len(images))
offset = len(header) + 16 * len(images)
directory = b""
payload = b""
for size, image in images:
    dimension = size % 256
    directory += struct.pack("<BBBBHHII", dimension, dimension, 0, 0, 1, 32, len(image), offset)
    payload += image
    offset += len(image)

target = icons / "icon.ico"
target.write_bytes(header + directory + payload)
assert target.stat().st_size == offset
print(f"Generated standard Windows ICO: {target.name}, {len(images)} sizes")
