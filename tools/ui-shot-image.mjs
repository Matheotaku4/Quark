#!/usr/bin/env node
// Outil des captures de référence de l'interface : conversion XWD -> PNG et
// comparaison d'images sans dépendance externe (zlib intégré à Node).
// Utilisé par tools/ui-screenshots.sh et testé par ui-tests/ui-shot-image.test.mjs.

import { readFileSync, writeFileSync } from "node:fs";
import { deflateSync, inflateSync } from "node:zlib";

const PNG_SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();

export function crc32(bytes) {
  let c = 0xffffffff;
  for (const byte of bytes) c = CRC_TABLE[(c ^ byte) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length, 0);
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body), 0);
  return Buffer.concat([length, body, crc]);
}

/// Encode des pixels RGB (3 octets par pixel, de haut en bas) en PNG 8 bits.
export function encodePng(width, height, rgb) {
  if (rgb.length !== width * height * 3) throw new Error("dimensions RGB invalides");
  const stride = width * 3;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y++) {
    raw[y * (stride + 1)] = 0;
    rgb.copy(raw, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 2;
  return Buffer.concat([
    PNG_SIGNATURE,
    pngChunk("IHDR", ihdr),
    pngChunk("IDAT", deflateSync(raw, { level: 9 })),
    pngChunk("IEND", Buffer.alloc(0)),
  ]);
}

function paeth(left, up, upLeft) {
  const estimate = left + up - upLeft;
  const a = Math.abs(estimate - left);
  const b = Math.abs(estimate - up);
  const c = Math.abs(estimate - upLeft);
  if (a <= b && a <= c) return left;
  return b <= c ? up : upLeft;
}

/// Décode un PNG 8 bits RGB ou RGBA (sans entrelacement) en pixels RGB.
export function decodePng(buffer) {
  if (buffer.length < 8 || !buffer.subarray(0, 8).equals(PNG_SIGNATURE)) throw new Error("PNG invalide");
  let offset = 8;
  let width = 0;
  let height = 0;
  let colorType = 0;
  const idat = [];
  while (offset + 8 <= buffer.length) {
    const length = buffer.readUInt32BE(offset);
    const type = buffer.toString("ascii", offset + 4, offset + 8);
    const data = buffer.subarray(offset + 8, offset + 8 + length);
    offset += 12 + length;
    if (type === "IHDR") {
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      const bitDepth = data[8];
      colorType = data[9];
      if (bitDepth !== 8 || (colorType !== 2 && colorType !== 6) || data[10] !== 0 || data[11] !== 0 || data[12] !== 0) {
        throw new Error("PNG non pris en charge (8 bits RGB/RGBA sans entrelacement attendu)");
      }
    } else if (type === "IDAT") idat.push(data);
    else if (type === "IEND") break;
  }
  if (!width || !height || !idat.length) throw new Error("PNG incomplet");
  const channels = colorType === 6 ? 4 : 3;
  const raw = inflateSync(Buffer.concat(idat));
  const stride = width * channels;
  if (raw.length < (stride + 1) * height) throw new Error("PNG tronqué");
  const pixels = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    const rowIn = y * (stride + 1) + 1;
    const rowOut = y * stride;
    for (let x = 0; x < stride; x++) {
      const value = raw[rowIn + x];
      const left = x >= channels ? pixels[rowOut + x - channels] : 0;
      const up = y > 0 ? pixels[rowOut + x - stride] : 0;
      const upLeft = y > 0 && x >= channels ? pixels[rowOut + x - stride - channels] : 0;
      let out;
      if (filter === 0) out = value;
      else if (filter === 1) out = value + left;
      else if (filter === 2) out = value + up;
      else if (filter === 3) out = value + ((left + up) >> 1);
      else if (filter === 4) out = value + paeth(left, up, upLeft);
      else throw new Error(`filtre PNG inconnu : ${filter}`);
      pixels[rowOut + x] = out & 0xff;
    }
  }
  if (channels === 3) return { width, height, data: pixels };
  const rgb = Buffer.alloc(width * height * 3);
  for (let index = 0, source = 0; index < width * height; index++, source += 4) {
    rgb[index * 3] = pixels[source];
    rgb[index * 3 + 1] = pixels[source + 1];
    rgb[index * 3 + 2] = pixels[source + 2];
  }
  return { width, height, data: rgb };
}

/// Lit une capture XWD (ZPixmap, 24/32 bits) produite par `xwd -root`.
export function parseXwd(buffer) {
  if (buffer.length < 100) throw new Error("XWD tronqué");
  const names = [
    "headerSize", "fileVersion", "pixmapFormat", "pixmapDepth", "pixmapWidth", "pixmapHeight",
    "xoffset", "byteOrder", "bitmapUnit", "bitmapBitOrder", "bitmapPad", "bitsPerPixel",
    "bytesPerLine", "visualClass", "redMask", "greenMask", "blueMask", "bitsPerRgb",
    "colormapEntries", "ncolors", "windowWidth", "windowHeight", "windowX", "windowY", "windowBdrwidth",
  ];
  const header = {};
  names.forEach((name, index) => {
    header[name] = buffer.readUInt32BE(index * 4);
  });
  if (header.fileVersion !== 7) throw new Error(`XWD : version ${header.fileVersion} non prise en charge`);
  if (header.pixmapFormat !== 2) throw new Error("XWD : seul ZPixmap est pris en charge");
  const bytesPerPixel = header.bitsPerPixel / 8;
  if (!Number.isInteger(bytesPerPixel) || bytesPerPixel < 2 || bytesPerPixel > 4) {
    throw new Error("XWD : format de pixel non pris en charge");
  }
  const dataOffset = header.headerSize + header.ncolors * 12;
  if (dataOffset + header.bytesPerLine * header.pixmapHeight > buffer.length) throw new Error("XWD tronqué");
  const channel = (pixel, mask) => {
    if (!mask) return 0;
    let shift = 0;
    while (((mask >>> shift) & 1) === 0) shift++;
    const maximum = mask >>> shift;
    const value = (pixel & mask) >>> shift;
    return maximum === 255 ? value : Math.round((value * 255) / maximum);
  };
  const rgb = Buffer.alloc(header.pixmapWidth * header.pixmapHeight * 3);
  for (let y = 0; y < header.pixmapHeight; y++) {
    for (let x = 0; x < header.pixmapWidth; x++) {
      const at = dataOffset + y * header.bytesPerLine + x * bytesPerPixel;
      const pixel = header.byteOrder === 0 ? buffer.readUIntLE(at, bytesPerPixel) : buffer.readUIntBE(at, bytesPerPixel);
      const out = (y * header.pixmapWidth + x) * 3;
      rgb[out] = channel(pixel, header.redMask);
      rgb[out + 1] = channel(pixel, header.greenMask);
      rgb[out + 2] = channel(pixel, header.blueMask);
    }
  }
  return { width: header.pixmapWidth, height: header.pixmapHeight, data: rgb };
}

/// Compare deux PNG pixel par pixel. Un pixel diffère quand un canal dépasse
/// `channelTolerance`. L'image de différence montre la capture en gris et les
/// pixels différents en rouge.
export function comparePng(referenceBuffer, actualBuffer, options = {}) {
  const { maxDiff = 0, channelTolerance = 0 } = options;
  const reference = decodePng(referenceBuffer);
  const actual = decodePng(actualBuffer);
  const sameSize = reference.width === actual.width && reference.height === actual.height;
  if (!sameSize) {
    return {
      ok: false,
      reason: "dimensions",
      diffPixels: -1,
      totalPixels: actual.width * actual.height,
      referenceWidth: reference.width,
      referenceHeight: reference.height,
      actualWidth: actual.width,
      actualHeight: actual.height,
      diff: null,
    };
  }
  const totalPixels = actual.width * actual.height;
  let diffPixels = 0;
  const diff = Buffer.alloc(totalPixels * 3);
  for (let index = 0; index < totalPixels; index++) {
    const at = index * 3;
    const dr = Math.abs(reference.data[at] - actual.data[at]);
    const dg = Math.abs(reference.data[at + 1] - actual.data[at + 1]);
    const db = Math.abs(reference.data[at + 2] - actual.data[at + 2]);
    const changed = dr > channelTolerance || dg > channelTolerance || db > channelTolerance;
    if (changed) diffPixels++;
    if (changed) {
      diff[at] = 255;
      diff[at + 1] = 40;
      diff[at + 2] = 40;
    } else {
      const gray = Math.round((0.299 * actual.data[at] + 0.587 * actual.data[at + 1] + 0.114 * actual.data[at + 2]) * 0.35);
      diff[at] = gray;
      diff[at + 1] = gray;
      diff[at + 2] = gray;
    }
  }
  return {
    ok: diffPixels <= maxDiff,
    reason: diffPixels <= maxDiff ? "identical" : "pixels",
    diffPixels,
    totalPixels,
    width: actual.width,
    height: actual.height,
    diff,
  };
}

/// Compare deux PNG avec une métrique portable : chaque bloc de `block`
/// pixels est réduit à sa couleur moyenne, puis les moyennes sont comparées.
/// Les écarts de lissage des polices et des icônes disparaissent presque
/// entièrement, alors qu'un déplacement, une couleur ou un élément manquant
/// change la moyenne des blocs concernés.
export function comparePortablePng(referenceBuffer, actualBuffer, options = {}) {
  const {
    block = 24,
    blockTolerance = 24,
    maxBlocks = 0,
    maxMeanDelta = 1.5,
  } = options;
  const reference = decodePng(referenceBuffer);
  const actual = decodePng(actualBuffer);
  if (reference.width !== actual.width || reference.height !== actual.height) {
    return {
      ok: false,
      reason: "dimensions",
      blocksChanged: -1,
      totalBlocks: 0,
      referenceWidth: reference.width,
      referenceHeight: reference.height,
      actualWidth: actual.width,
      actualHeight: actual.height,
      diff: null,
    };
  }
  const width = actual.width;
  const height = actual.height;
  const diff = Buffer.alloc(width * height * 3);
  let blocks = 0;
  let blocksChanged = 0;
  let maxBlockDelta = 0;
  let sumDelta = 0;
  for (let by = 0; by < height; by += block) {
    for (let bx = 0; bx < width; bx += block) {
      const blockWidth = Math.min(block, width - bx);
      const blockHeight = Math.min(block, height - by);
      let dr = 0;
      let dg = 0;
      let db = 0;
      for (let y = by; y < by + blockHeight; y++) {
        for (let x = bx; x < bx + blockWidth; x++) {
          const at = (y * width + x) * 3;
          dr += reference.data[at] - actual.data[at];
          dg += reference.data[at + 1] - actual.data[at + 1];
          db += reference.data[at + 2] - actual.data[at + 2];
        }
      }
      const pixels = blockWidth * blockHeight;
      const delta = Math.max(Math.abs(dr / pixels), Math.abs(dg / pixels), Math.abs(db / pixels));
      const changed = delta > blockTolerance;
      blocks++;
      if (changed) blocksChanged++;
      if (delta > maxBlockDelta) maxBlockDelta = delta;
      sumDelta += delta;
      for (let y = by; y < by + blockHeight; y++) {
        for (let x = bx; x < bx + blockWidth; x++) {
          const at = (y * width + x) * 3;
          if (changed) {
            diff[at] = 255;
            diff[at + 1] = 40;
            diff[at + 2] = 40;
          } else {
            const gray = Math.round(
              (0.299 * actual.data[at] + 0.587 * actual.data[at + 1] + 0.114 * actual.data[at + 2]) * 0.35,
            );
            diff[at] = gray;
            diff[at + 1] = gray;
            diff[at + 2] = gray;
          }
        }
      }
    }
  }
  const meanDelta = blocks ? sumDelta / blocks : 0;
  const ok = blocksChanged <= maxBlocks && meanDelta <= maxMeanDelta;
  return {
    ok,
    reason: ok ? "identical" : blocksChanged > maxBlocks ? "blocks" : "mean",
    blocksChanged,
    totalBlocks: blocks,
    maxBlockDelta,
    meanDelta,
    block,
    blockTolerance,
    maxBlocks,
    maxMeanDelta,
    width,
    height,
    diff,
  };
}

function main(argv) {
  const [command, ...args] = argv;
  if (command === "xwd2png" && args.length === 2) {
    const image = parseXwd(readFileSync(args[0]));
    writeFileSync(args[1], encodePng(image.width, image.height, image.data));
    return 0;
  }
  if (command === "compare-portable" && args.length >= 3) {
    const [referencePath, actualPath, diffPath, blockRaw, toleranceRaw, maxBlocksRaw, maxMeanRaw] = args;
    const options = {
      block: Number(blockRaw || 24),
      blockTolerance: Number(toleranceRaw || 24),
      maxBlocks: Number(maxBlocksRaw || 0),
      maxMeanDelta: Number(maxMeanRaw || 1.5),
    };
    const result = comparePortablePng(readFileSync(referencePath), readFileSync(actualPath), options);
    if (result.reason === "dimensions") {
      console.error(
        `dimensions différentes : référence ${result.referenceWidth}x${result.referenceHeight}, capture ${result.actualWidth}x${result.actualHeight}`,
      );
      return 1;
    }
    if (!result.ok && result.diff) writeFileSync(diffPath, encodePng(result.width, result.height, result.diff));
    console.log(
      `${result.blocksChanged} bloc(s) sur ${result.totalBlocks} au-delà de ${result.blockTolerance} (écart maximal ${result.maxBlockDelta.toFixed(1)}, moyenne ${result.meanDelta.toFixed(2)}, bloc ${result.block}px, moyenne autorisée ${result.maxMeanDelta}, blocs autorisés ${result.maxBlocks})`,
    );
    return result.ok ? 0 : 1;
  }
  if (command === "compare" && args.length >= 3) {
    const [referencePath, actualPath, diffPath, maxDiffRaw, toleranceRaw] = args;
    const options = { maxDiff: Number(maxDiffRaw || 0), channelTolerance: Number(toleranceRaw || 0) };
    const result = comparePng(readFileSync(referencePath), readFileSync(actualPath), options);
    if (result.reason === "dimensions") {
      console.error(
        `dimensions différentes : référence ${result.referenceWidth}x${result.referenceHeight}, capture ${result.actualWidth}x${result.actualHeight}`,
      );
      return 1;
    }
    if (result.diffPixels > 0 && result.diff) writeFileSync(diffPath, encodePng(result.width, result.height, result.diff));
    console.log(
      `${result.diffPixels} pixel(s) différent(s) sur ${result.totalPixels} (écart maximal autorisé : ${options.maxDiff}, tolérance de canal : ${options.channelTolerance})`,
    );
    return result.ok ? 0 : 1;
  }
  console.error("Usage : ui-shot-image.mjs xwd2png <entrée.xwd> <sortie.png>");
  console.error("        ui-shot-image.mjs compare <référence.png> <capture.png> <différence.png> [pixels autorisés] [tolérance canal]");
  console.error("        ui-shot-image.mjs compare-portable <référence.png> <capture.png> <différence.png> [bloc px] [tolérance bloc] [blocs autorisés] [moyenne autorisée]");
  return 2;
}

if (process.argv[1] && process.argv[1].endsWith("ui-shot-image.mjs")) {
  process.exitCode = main(process.argv.slice(2));
}
