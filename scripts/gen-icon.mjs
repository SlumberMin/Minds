/**
 * Generates the placeholder app icons (apps/desktop/src-tauri/icons/icon.png
 * and icon.ico) without external tooling: a hand-rolled PNG encoder plus a
 * minimal ICO container. Replace with the real brand mark once the identity
 * is decided.
 */

import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { deflateSync } from "node:zlib";

const BACKGROUND = [23, 23, 26, 255]; // #17171A
const RING = [228, 228, 233, 255]; // #E4E4E9

const PNG_CRC_TABLE = new Int32Array(256);
for (let n = 0; n < 256; n++) {
	let c = n;
	for (let k = 0; k < 8; k++) {
		c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
	}
	PNG_CRC_TABLE[n] = c;
}

function crc32(buf) {
	let crc = 0xffffffff;
	for (const byte of buf) {
		crc = PNG_CRC_TABLE[(crc ^ byte) & 0xff] ^ (crc >>> 8);
	}
	return (crc ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
	const len = Buffer.alloc(4);
	len.writeUInt32BE(data.length);
	const typeBuf = Buffer.from(type, "ascii");
	const crcBuf = Buffer.alloc(4);
	crcBuf.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])));
	return Buffer.concat([len, typeBuf, data, crcBuf]);
}

/** Render the mark at `size` and return an RGBA PNG buffer. */
function renderPng(size) {
	const raw = Buffer.alloc(size * (1 + size * 4));
	const center = size / 2;
	const outer = size * (140 / 512);
	const inner = size * (96 / 512);
	for (let y = 0; y < size; y++) {
		const rowStart = y * (1 + size * 4);
		raw[rowStart] = 0; // filter: none
		for (let x = 0; x < size; x++) {
			const distance = Math.hypot(x + 0.5 - center, y + 0.5 - center);
			const [r, g, b, a] = distance <= outer && distance > inner ? RING : BACKGROUND;
			const start = rowStart + 1 + x * 4;
			raw[start] = r;
			raw[start + 1] = g;
			raw[start + 2] = b;
			raw[start + 3] = a;
		}
	}

	const ihdr = Buffer.alloc(13);
	ihdr.writeUInt32BE(size, 0);
	ihdr.writeUInt32BE(size, 4);
	ihdr[8] = 8; // bit depth
	ihdr[9] = 6; // color type: RGBA
	ihdr[10] = 0; // compression
	ihdr[11] = 0; // filter
	ihdr[12] = 0; // interlace

	return Buffer.concat([
		Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
		pngChunk("IHDR", ihdr),
		pngChunk("IDAT", deflateSync(raw)),
		pngChunk("IEND", Buffer.alloc(0)),
	]);
}

/** Wrap a single PNG into an ICO container (PNG-compressed icon, 256 px). */
function toIco(png, size) {
	const header = Buffer.alloc(6);
	header.writeUInt16LE(0, 0); // reserved
	header.writeUInt16LE(1, 2); // type: icon
	header.writeUInt16LE(1, 4); // image count

	const entry = Buffer.alloc(16);
	entry[0] = size >= 256 ? 0 : size; // width (0 means 256)
	entry[1] = size >= 256 ? 0 : size; // height
	entry[2] = 0; // palette colors
	entry[3] = 0; // reserved
	entry.writeUInt16LE(1, 4); // color planes
	entry.writeUInt16LE(32, 6); // bits per pixel
	entry.writeUInt32LE(png.length, 8); // bytes of image data
	entry.writeUInt32LE(22, 12); // offset of image data

	return Buffer.concat([header, entry, png]);
}

const outDir = join(dirname(fileURLToPath(import.meta.url)), "../apps/desktop/src-tauri/icons");
mkdirSync(outDir, { recursive: true });

const iconPng = renderPng(512);
writeFileSync(join(outDir, "icon.png"), iconPng);

const iconIco = toIco(renderPng(256), 256);
writeFileSync(join(outDir, "icon.ico"), iconIco);

console.log(
	`wrote icon.png (${iconPng.length} bytes) and icon.ico (${iconIco.length} bytes) to ${outDir}`,
);
